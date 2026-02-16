use crate::app::state::WsServerMessage;
use crate::domain::rules::{GameState, GameStatus, Move, RulesConfig, ZoneTarget};
use crate::infra::db::MongoRepo;
use crate::infra::models::MatchDocument;
use chrono::Utc;
use rand::distributions::Alphanumeric;
use rand::{thread_rng, Rng};
use serde_json::json;
use std::collections::HashMap;
use std::env;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::{broadcast, mpsc, RwLock};

static HTTP_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

const AI_TURN_DELAY_MS: u64 = 3000;

#[derive(Clone)]
pub struct MatchManager {
    repo: MongoRepo,
    matches: Arc<RwLock<HashMap<String, MatchHandle>>>,
}

#[derive(Clone)]
pub struct MatchHandle {
    pub tx: mpsc::Sender<MatchCommand>,
    pub events: broadcast::Sender<WsServerMessage>,
}

#[derive(Debug)]
pub enum MatchCommand {
    Join { user_id: String },
    UpdatePlayers { players: Vec<String> },
    PlayerMove { user_id: String, mv: Move },
    GetState { reply: tokio::sync::oneshot::Sender<GameState> },
    /// Sent by the turn-timer task when the deadline expires.
    TimerExpired { deadline_ms: u64 },
}

impl MatchManager {
    pub fn new(repo: MongoRepo) -> Self {
        Self {
            repo,
            matches: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub async fn create_match(
        &self,
        user_id: String,
        mode: String,
        difficulty: Option<String>,
    ) -> anyhow::Result<MatchDocument> {
        let invite_code = random_code();
        let ai_profile = if mode == "pvai" { difficulty } else { None };
        let mut players = vec![user_id];
        let other_id = if mode == "pvai" {
            let ai_name = format!("AI {}", random_ai_name());
            players.push(ai_name.clone());
            ai_name
        } else {
            String::new()
        };
        let game = GameState::new(&players[0], &other_id, RulesConfig::default());
        let doc = MatchDocument {
            _id: uuid::Uuid::new_v4().to_string(),
            status: if mode == "pvai" {
                "active".to_string()
            } else {
                "waiting".to_string()
            },
            players,
            invite_code,
            state_json: serde_json::to_string(&game)?,
            updated_at: Utc::now(),
            winner: None,
            mode,
            ai_profile,
        };
        self.repo.save_match(&doc).await?;
        if doc.mode == "pvai" {
            self.spawn_if_needed(doc.clone()).await?;
        }
        Ok(doc)
    }

    pub async fn join_match(
        &self,
        user_id: String,
        invite_code: &str,
    ) -> anyhow::Result<MatchDocument> {
        let mut doc = self
            .repo
            .find_match_by_invite(invite_code)
            .await?
            .ok_or_else(|| anyhow::anyhow!("not found"))?;
        if !doc.players.contains(&user_id) && doc.players.len() < 2 {
            doc.players.push(user_id.clone());
            doc.status = "active".to_string();
            doc.updated_at = Utc::now();
            let mut state: GameState =
                serde_json::from_str(&doc.state_json).unwrap_or_else(|_| {
                    GameState::new("p1", "p2", RulesConfig::default())
                });
            if state.players[1].id.is_empty() {
                state.players[1].id = user_id;
                doc.state_json = serde_json::to_string(&state)?;
            }
            self.repo.save_match(&doc).await?;
            if let Some(handle) = self.matches.read().await.get(&doc._id).cloned() {
                let _ = handle
                    .tx
                    .send(MatchCommand::UpdatePlayers {
                        players: doc.players.clone(),
                    })
                    .await;
            }
        }
        self.spawn_if_needed(doc.clone()).await?;
        Ok(doc)
    }

    pub async fn get_match(&self, match_id: String) -> anyhow::Result<MatchDocument> {
        let doc = self
            .repo
            .get_match(&match_id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("not found"))?;
        self.spawn_if_needed(doc.clone()).await?;
        Ok(doc)
    }

    pub async fn handle_for(&self, match_id: String) -> anyhow::Result<MatchHandle> {
        if let Some(handle) = self.matches.read().await.get(&match_id).cloned() {
            return Ok(handle);
        }
        let doc = self
            .repo
            .get_match(&match_id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("not found"))?;
        self.spawn_if_needed(doc.clone()).await?;
        let handle = self
            .matches
            .read()
            .await
            .get(&doc._id)
            .cloned()
            .ok_or_else(|| {
                tracing::warn!(match_id = %doc._id, "handle_for spawn failed");
                anyhow::anyhow!("spawn failed")
            })?;
        tracing::info!(match_id = %doc._id, "handle_for ok");
        Ok(handle)
    }

    async fn spawn_if_needed(&self, doc: MatchDocument) -> anyhow::Result<()> {
        if self.matches.read().await.contains_key(&doc._id) {
            return Ok(());
        }
        let (tx, mut rx) = mpsc::channel::<MatchCommand>(64);
        let (events, _) = broadcast::channel::<WsServerMessage>(128);
        let repo = self.repo.clone();
        let match_id = doc._id.clone();
        let handle = MatchHandle {
            tx,
            events: events.clone(),
        };
        self.matches
            .write()
            .await
            .insert(match_id.clone(), handle.clone());

        let tx_for_timer = handle.tx.clone();
        tokio::spawn(async move {
            let mut state: GameState =
                serde_json::from_str(&doc.state_json).unwrap_or_else(|_| {
                    GameState::new("p1", "p2", RulesConfig::default())
                });
            let mut players = doc.players.clone();
            let mode = doc.mode.clone();
            let mut recent_fingerprints: std::collections::VecDeque<String> =
                std::collections::VecDeque::with_capacity(8);
            let mut state_version: u64 = 0;

            // Helper: broadcast state, save to DB, and schedule the turn timer.
            macro_rules! broadcast_and_schedule {
                () => {
                    state_version = state_version.saturating_add(1);
                    // In pvai, AI turns use a 3s delay (so the AI "thinks" before playing)
                    if mode == "pvai" && state.status == GameStatus::InProgress && state.turn_player == 1 {
                        let now = SystemTime::now()
                            .duration_since(UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_millis() as u64;
                        state.turn_deadline_ms = Some(now + AI_TURN_DELAY_MS);
                    }
                    // Send state and event together so they always arrive in order (avoids broadcast lag reordering)
                    let event_payload = state.last_event.as_ref().and_then(|e| serde_json::to_value(e).ok());
                    let _ = events.send(WsServerMessage {
                        kind: "match_update".to_string(),
                        payload: json!({
                            "state": serde_json::to_value(&state).unwrap_or(json!({})),
                            "event": event_payload,
                            "version": state_version,
                        }),
                    });
                    let _ = repo.save_match(&MatchDocument {
                        _id: match_id.clone(),
                        status: if players.len() == 2 { "active".to_string() } else { doc.status.clone() },
                        players: players.clone(),
                        invite_code: doc.invite_code.clone(),
                        state_json: serde_json::to_string(&state).unwrap_or_default(),
                        updated_at: Utc::now(),
                        winner: doc.winner.clone(),
                        mode: doc.mode.clone(),
                        ai_profile: doc.ai_profile.clone(),
                    }).await;
                    if let Some(deadline) = state.turn_deadline_ms {
                        schedule_turn_timer(tx_for_timer.clone(), deadline);
                    }
                }
            }

            // Schedule initial timer for the game in progress
            if state.status == GameStatus::InProgress {
                let deadline = if mode == "pvai" && state.turn_player == 1 {
                    let now = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_millis() as u64;
                    state.turn_deadline_ms = Some(now + AI_TURN_DELAY_MS);
                    state.turn_deadline_ms
                } else {
                    state.turn_deadline_ms
                };
                if let Some(d) = deadline {
                    schedule_turn_timer(tx_for_timer.clone(), d);
                }
            }

            while let Some(cmd) = rx.recv().await {
                match cmd {
                    MatchCommand::Join { user_id } => {
                        tracing::info!(match_id = %match_id, user_id = %user_id, "match Join");
                        let _ = events.send(snapshot_message(&state));
                    }
                    MatchCommand::UpdatePlayers { players: updated } => {
                        players = updated;
                        if players.len() == 2 {
                            state.players[1].id = players[1].to_string();
                        }
                        let _ = events.send(snapshot_message(&state));
                    }
                    MatchCommand::GetState { reply } => {
                        tracing::debug!(match_id = %match_id, "match GetState");
                        let _ = reply.send(state.clone());
                    }
                    MatchCommand::TimerExpired { deadline_ms } => {
                        // Only act if the deadline still matches (hasn't been reset by a move)
                        if state.turn_deadline_ms != Some(deadline_ms) {
                            tracing::debug!(match_id = %match_id, "timer expired but deadline changed, ignoring");
                            continue;
                        }
                        if state.status != GameStatus::InProgress {
                            continue;
                        }
                        let player = state.turn_player;
                        let legal = state.legal_moves(player);
                        tracing::info!(match_id = %match_id, player = player, legal_count = legal.len(), "turn timer expired, auto-playing");
                        if legal.is_empty() {
                            // Drawing and discarding should always be available; if empty, log and skip
                            tracing::warn!(match_id = %match_id, "timer: zero legal moves (unexpected), skipping");
                            continue;
                        }
                        let mv = pick_ai_move(&state, player, doc.ai_profile.as_deref().unwrap_or(""))
                            .await
                            .unwrap_or_else(|| legal[0].clone());
                        tracing::info!(match_id = %match_id, mv = ?mv, "auto-play move");

                        // Check for cycle BEFORE applying: simulate move, if result would repeat state use meaningful move instead
                        let would_cycle = {
                            let mut sim = state.clone();
                            if sim.apply_move(player, mv.clone()).is_ok() {
                                let turn_ended = sim.turn_player != player;
                                !turn_ended && recent_fingerprints.contains(&sim.loop_fingerprint())
                            } else {
                                false
                            }
                        };

                        let (mv_to_apply, force_end) = if would_cycle {
                            if let Some(meaningful) = pick_meaningful_move(&legal, &state, player) {
                                tracing::info!(match_id = %match_id, mv = ?meaningful, "state cycle avoided, using meaningful move");
                                (meaningful, false)
                            } else if state.players[player].staged_hand.is_some() {
                                if let Some(discard) = legal.iter().find(|m| matches!(m, Move::DiscardToWaste { .. })) {
                                    tracing::info!(match_id = %match_id, "cycle avoid: discard staged card (turn ends)");
                                    (discard.clone(), false)
                                } else {
                                    tracing::info!(match_id = %match_id, "cycle avoid: no discard available, passing turn");
                                    (mv.clone(), true)
                                }
                            } else {
                                tracing::info!(match_id = %match_id, "cycle avoid: no draw/discard possible, passing turn");
                                (mv.clone(), true)
                            }
                        } else {
                            (mv, false)
                        };

                        if force_end {
                            recent_fingerprints.clear();
                            state.force_end_turn();
                            broadcast_and_schedule!();
                            continue;
                        }

                        if matches!(mv_to_apply, Move::DiscardToWaste { .. }) {
                            recent_fingerprints.clear();
                        }
                        if let Err(e) = state.apply_move(player, mv_to_apply.clone()) {
                            tracing::warn!(match_id = %match_id, error = ?e, mv = ?mv_to_apply, "auto-play apply_move FAILED");
                            continue;
                        }

                        let turn_ended = state.turn_player != player;
                        if turn_ended {
                            recent_fingerprints.clear();
                        }
                        let fp = state.loop_fingerprint();
                        if !turn_ended {
                            recent_fingerprints.push_back(fp);
                            if recent_fingerprints.len() > 6 {
                                recent_fingerprints.pop_front();
                            }
                        }
                        broadcast_and_schedule!();
                    }
                    MatchCommand::PlayerMove { user_id, mv } => {
                        let player = if mode == "pvai" {
                            if players.first().map(|s| s.as_str()) == Some(&user_id) {
                                state.turn_player
                            } else {
                                players.iter().position(|id| *id == user_id).unwrap_or(usize::MAX)
                            }
                        } else {
                            players.iter().position(|id| *id == user_id).unwrap_or(usize::MAX)
                        };
                        tracing::info!(
                            match_id = %match_id,
                            user_id = %user_id,
                            player_index = player,
                            turn_player = state.turn_player,
                            mv = ?mv,
                            "match PlayerMove"
                        );
                        if player == usize::MAX {
                            tracing::warn!(match_id = %match_id, user_id = %user_id, players = ?players, "unknown player");
                            let _ = events.send(WsServerMessage {
                                kind: "error".to_string(),
                                payload: json!({ "reason": "unknown player" }),
                            });
                            continue;
                        }
                        if player != state.turn_player {
                            tracing::warn!(
                                match_id = %match_id,
                                player = player,
                                turn_player = state.turn_player,
                                "not your turn"
                            );
                            let _ = events.send(WsServerMessage {
                                kind: "error".to_string(),
                                payload: json!({ "reason": "not your turn" }),
                            });
                            continue;
                        }
                        let legal = state.legal_moves(player);
                        tracing::info!(
                            match_id = %match_id,
                            legal_count = legal.len(),
                            legal_moves = ?legal,
                            "legal moves before apply"
                        );
                        let prev_turn = state.turn_player;
                        match state.apply_move(player, mv.clone()) {
                            Ok(()) => {
                                if state.turn_player != prev_turn {
                                    recent_fingerprints.clear();
                                }
                                tracing::info!(match_id = %match_id, "apply_move OK");
                            }
                            Err(e) => {
                                tracing::warn!(match_id = %match_id, error = ?e, mv = ?mv, "apply_move FAILED");
                                let _ = events.send(WsServerMessage {
                                    kind: "error".to_string(),
                                    payload: json!({ "reason": format!("{e}") }),
                                });
                                continue;
                            }
                        }
                        broadcast_and_schedule!();
                    }
                }
            }
        });
        Ok(())
    }
}

/// Schedule a tokio task that sends `TimerExpired` after the deadline passes.
fn schedule_turn_timer(tx: mpsc::Sender<MatchCommand>, deadline_ms: u64) {
    tokio::spawn(async move {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        if deadline_ms > now {
            tokio::time::sleep(Duration::from_millis(deadline_ms - now)).await;
        }
        let _ = tx.send(MatchCommand::TimerExpired { deadline_ms }).await;
    });
}

/// Pick a legal move for auto-play.
/// Uses Python AI service when AI_SERVICE_URL is set, else heuristic fallback.
/// Overrides house-only moves with Draw when available to prevent infinite loops.
async fn pick_ai_move(state: &GameState, player: usize, ai_profile: &str) -> Option<Move> {
    let legal = state.legal_moves(player);
    if legal.is_empty() {
        return None;
    }

    let has_foundation = legal.iter().any(|m| matches!(m, Move::Play { target: ZoneTarget::Foundation { .. }, .. }));

    let mut mv = if let Ok(url) = env::var("AI_SERVICE_URL") {
        call_python_ai(&url, state, player, ai_profile, &legal).await
            .or_else(|| pick_auto_move(state, player))
    } else {
        pick_auto_move(state, player)
    }?;

    // Override: when a foundation play exists, always prefer it (avoids Tonj - opponent stealing turn)
    if has_foundation && !matches!(mv, Move::Play { target: ZoneTarget::Foundation { .. }, .. }) {
        if let Some(foundation_mv) = legal.iter().find(|m| matches!(m, Move::Play { target: ZoneTarget::Foundation { .. }, .. })) {
            mv = foundation_mv.clone();
        }
    }

    Some(mv)
}

async fn call_python_ai(
    base_url: &str,
    state: &GameState,
    player: usize,
    ai_profile: &str,
    legal: &[Move],
) -> Option<Move> {
    let client = HTTP_CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(2))
            .build()
            .expect("reqwest client")
    });
    let url = format!("{}/move", base_url.trim_end_matches('/'));
    let body = serde_json::json!({
        "state": state,
        "player": player,
        "ai_profile": ai_profile,
        "legal_moves": legal,
    });
    let res = client
        .post(&url)
        .json(&body)
        .send()
        .await
        .ok()?;
    if !res.status().is_success() {
        tracing::warn!(status = %res.status(), "Python AI service error");
        return None;
    }
    let body: serde_json::Value = res.json().await.ok()?;
    let idx = body.get("move_index")?.as_u64()? as usize;
    legal.get(idx).cloned()
}

/// Pick a move that makes progress (reserve, draw, foundation, discard) — avoids house-to-house.
/// Used when we detect a state cycle to break out without ending the turn.
fn pick_meaningful_move(legal: &[Move], state: &GameState, player: usize) -> Option<Move> {
    if legal.is_empty() {
        return None;
    }
    let reserve_top = state.players[player].reserve.last().copied();
    let is_reserve = |mv: &Move| -> bool {
        if let Move::Play { card, .. } = mv {
            reserve_top.map_or(false, |rt| *card == rt)
        } else {
            false
        }
    };
    let is_foundation = |mv: &Move| -> bool {
        matches!(mv, Move::Play { target: ZoneTarget::Foundation { .. }, .. })
    };
    let is_house = |mv: &Move| -> bool {
        matches!(mv, Move::Play { target: ZoneTarget::House { .. }, .. })
    };

    // 1. Reserve → foundation
    if let Some(mv) = legal.iter().find(|m| is_reserve(m) && is_foundation(m)) {
        return Some((*mv).clone());
    }
    // 2. Any → foundation
    if let Some(mv) = legal.iter().find(|m| is_foundation(m)) {
        return Some((*mv).clone());
    }
    // 3. Reserve → any (not house)
    if let Some(mv) = legal.iter().find(|m| is_reserve(m) && !is_house(m)) {
        return Some((*mv).clone());
    }
    // 4. Flip waste into hand (when hand empty)
    if let Some(mv) = legal.iter().find(|m| matches!(m, Move::FlipWasteIntoHand)) {
        return Some((*mv).clone());
    }
    // 5. Draw from hand (reveal top card)
    if let Some(mv) = legal.iter().find(|m| matches!(m, Move::DrawFromHand)) {
        return Some((*mv).clone());
    }
    // 6. Discard to waste
    if let Some(mv) = legal.iter().find(|m| matches!(m, Move::DiscardToWaste { .. })) {
        return Some((*mv).clone());
    }
    // 7. Reserve → house (still progress: using reserve)
    if let Some(mv) = legal.iter().find(|m| is_reserve(m)) {
        return Some((*mv).clone());
    }
    // 8. Staged hand → any (play the drawn card; must not leave it unplayed or force_end_turn would leave staged card)
    let staged = state.players[player].staged_hand;
    if let Some(mv) = legal.iter().find(|m| {
        if let Move::Play { card, .. } = m {
            staged == Some(*card)
        } else {
            false
        }
    }) {
        return Some((*mv).clone());
    }
    None
}

/// Pick a legal move for auto-play when the turn timer expires.
/// Priority: reserve→foundation, any→foundation, reserve→any, any play, draw, discard.
fn pick_auto_move(state: &GameState, player: usize) -> Option<Move> {
    let moves = state.legal_moves(player);
    if moves.is_empty() {
        return None;
    }
    let reserve_top = state.players[player].reserve.last().copied();
    let is_reserve = |mv: &Move| -> bool {
        if let Move::Play { card, .. } = mv {
            reserve_top.map_or(false, |rt| *card == rt)
        } else {
            false
        }
    };
    let is_foundation = |mv: &Move| -> bool {
        matches!(mv, Move::Play { target: ZoneTarget::Foundation { .. }, .. })
    };

    // 1. Reserve card → foundation
    if let Some(mv) = moves.iter().find(|m| is_reserve(m) && is_foundation(m)) {
        return Some(mv.clone());
    }
    // 2. Any card → foundation
    if let Some(mv) = moves.iter().find(|m| is_foundation(m)) {
        return Some(mv.clone());
    }
    // 3. Reserve card → any target
    if let Some(mv) = moves.iter().find(|m| is_reserve(m)) {
        return Some(mv.clone());
    }
    // 4. Any play move (includes house consolidation to free slots)
    if let Some(mv) = moves.iter().find(|m| matches!(m, Move::Play { .. })) {
        return Some(mv.clone());
    }
    // 5. Flip waste into hand
    if let Some(mv) = moves.iter().find(|m| matches!(m, Move::FlipWasteIntoHand)) {
        return Some(mv.clone());
    }
    // 6. Draw from hand
    if let Some(mv) = moves.iter().find(|m| matches!(m, Move::DrawFromHand)) {
        return Some(mv.clone());
    }
    // 7. Discard to waste
    if let Some(mv) = moves.iter().find(|m| matches!(m, Move::DiscardToWaste { .. })) {
        return Some(mv.clone());
    }
    // Fallback: just pick the first legal move (should always be covered above)
    moves.into_iter().next()
}

fn snapshot_message(state: &GameState) -> WsServerMessage {
    WsServerMessage {
        kind: "match_state".to_string(),
        payload: serde_json::to_value(state).unwrap_or(json!({})),
    }
}

fn random_code() -> String {
    thread_rng()
        .sample_iter(&Alphanumeric)
        .take(6)
        .map(char::from)
        .collect()
}

fn random_ai_name() -> &'static str {
    const NAMES: &[&str] = &[
        "Sandswift",
        "Desert Fox",
        "Oasis",
        "Mirage",
        "Palmfire",
        "Sandstorm",
        "Qamar",
        "Najm",
        "Falcon",
        "Zafir",
        "Rihan",
        "Aseel",
        "Layal",
        "Dune",
        "Sirocco",
    ];
    let idx = thread_rng().gen_range(0..NAMES.len());
    NAMES[idx]
}
