use crate::ai::bots::{AiProfile, Bot, HeuristicBot, IsmctsBot};
use crate::app::state::WsServerMessage;
use crate::domain::rules::{GameState, Move, RulesConfig};
use crate::infra::db::MongoRepo;
use crate::infra::models::MatchDocument;
use chrono::Utc;
use rand::distributions::Alphanumeric;
use rand::{thread_rng, Rng};
use serde_json::json;
use std::collections::HashMap;
use std::fs;
use std::sync::Arc;
use tokio::sync::{broadcast, mpsc, RwLock};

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

        tokio::spawn(async move {
            let mut state: GameState =
                serde_json::from_str(&doc.state_json).unwrap_or_else(|_| {
                    GameState::new("p1", "p2", RulesConfig::default())
                });
            let mut players = doc.players.clone();
            let ai_profile = doc.ai_profile.clone();
            let mode = doc.mode.clone();
            let ai_bot: Option<IsmctsBot> = ai_profile
                .as_ref()
                .and_then(|profile| load_profile(profile).ok())
                .map(|profile| IsmctsBot { profile });
            let baseline = HeuristicBot;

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
                    MatchCommand::PlayerMove { user_id, mv } => {
                        // In pvai mode, the human controls both sides (for testing).
                        // Resolve player index: match creator can act as either player.
                        let player = if mode == "pvai" {
                            // Human always plays as current turn_player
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
                        match state.apply_move(player, mv.clone()) {
                            Ok(()) => {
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
                        if true {
                            let _ = events.send(snapshot_message(&state));
                            if let Some(event) = &state.last_event {
                                let _ = events.send(WsServerMessage {
                                    kind: "match_event".to_string(),
                                    payload: serde_json::to_value(event).unwrap_or(json!({})),
                                });
                            }
                            // AI auto-play disabled for testing — human controls both sides.
                            // TODO: re-enable when hooking up real AI
                            if false && mode == "pvai" {
                                let mut ai_moves = 0;
                                tracing::info!(match_id = %match_id, turn_player = state.turn_player, "AI loop start");
                                while state.turn_player == 1
                                    && state.status == crate::domain::rules::GameStatus::InProgress
                                    && ai_moves < 200
                                {
                                    let ai_move = if let Some(bot) = &ai_bot {
                                        bot.select_move(&state, 1)
                                    } else {
                                        baseline.select_move(&state, 1)
                                    };
                                    if let Some(ai_mv) = ai_move {
                                        tracing::info!(match_id = %match_id, ai_move = ?ai_mv, ai_moves = ai_moves, "AI move");
                                        if state.apply_move(1, ai_mv.clone()).is_err() {
                                            tracing::warn!(match_id = %match_id, ai_move = ?ai_mv, "AI apply_move failed");
                                            break;
                                        }
                                        let _ = events.send(snapshot_message(&state));
                                        ai_moves += 1;
                                    } else {
                                        tracing::info!(match_id = %match_id, "AI no move available");
                                        break;
                                    }
                                }
                                tracing::info!(match_id = %match_id, ai_moves = ai_moves, turn_player = state.turn_player, "AI loop done");
                            }
                            let _ = repo.save_match(&MatchDocument {
                                _id: match_id.clone(),
                                status: if players.len() == 2 {
                                    "active".to_string()
                                } else {
                                    doc.status.clone()
                                },
                                players: players.clone(),
                                invite_code: doc.invite_code.clone(),
                                state_json: serde_json::to_string(&state).unwrap_or_default(),
                                updated_at: Utc::now(),
                                winner: doc.winner.clone(),
                                mode: doc.mode.clone(),
                                ai_profile: doc.ai_profile.clone(),
                            })
                            .await;
                        }
                    }
                }
            }
        });
        Ok(())
    }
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

fn load_profile(name: &str) -> anyhow::Result<AiProfile> {
    let data = fs::read_to_string(format!("assets/ai_profiles/{name}.json"))?;
    let profile = serde_json::from_str::<AiProfile>(&data)?;
    Ok(profile)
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
