//! Match registry: creates and joins matches and owns one [`MatchActor`] per live match.

use crate::app::error::AppError;
use crate::app::match_actor::MatchActor;
use crate::app::state::{MatchMetadata, WsServerMessage};
use crate::domain::rules::{display_name, GameState, GameStatus, Move, RulesConfig};
use crate::domain::viewer::AI_ID_PREFIX;
use crate::infra::db::MongoRepo;
use crate::infra::models::{AiDifficulty, MatchDocument, MatchMode, MatchStatus};
use chrono::Utc;
use rand::distributions::Alphanumeric;
use rand::{thread_rng, Rng};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{mpsc, RwLock};

const COMMAND_BUFFER: usize = 64;
const INVITE_CODE_LENGTH: usize = 6;

pub(crate) type Registry = Arc<RwLock<HashMap<String, MatchHandle>>>;

#[derive(Clone)]
pub struct MatchManager {
    repo: MongoRepo,
    matches: Registry,
    ai_service_url: Option<String>,
}

#[derive(Clone)]
pub struct MatchHandle {
    pub tx: mpsc::Sender<MatchCommand>,
}

#[derive(Debug)]
pub enum MatchCommand {
    /// Start sending this connection state updates projected for `viewer_index`.
    Subscribe {
        conn_id: u64,
        user_id: String,
        viewer_index: usize,
        tx: mpsc::Sender<WsServerMessage>,
    },
    Unsubscribe {
        conn_id: u64,
    },
    PlayerMove {
        conn_id: u64,
        user_id: String,
        mv: Move,
    },
    Resign {
        conn_id: u64,
        user_id: String,
    },
    /// The second seat was claimed in the database; adopt the started game.
    PlayerJoined {
        players: Vec<String>,
        state: Box<GameState>,
    },
}

impl MatchManager {
    pub fn new(repo: MongoRepo, ai_service_url: Option<String>) -> Self {
        Self {
            repo,
            matches: Arc::new(RwLock::new(HashMap::new())),
            ai_service_url,
        }
    }

    pub async fn create_match(
        &self,
        user_id: String,
        mode: MatchMode,
        difficulty: Option<AiDifficulty>,
    ) -> Result<MatchDocument, AppError> {
        let (players, game, status, ai_profile) = match mode {
            MatchMode::Pvai => {
                let ai_name = format!("{AI_ID_PREFIX}{}", random_ai_name());
                let game = GameState::new(&user_id, &ai_name, RulesConfig::default());
                let profile = difficulty
                    .unwrap_or(AiDifficulty::Medium)
                    .as_str()
                    .to_string();
                (
                    vec![user_id, ai_name],
                    game,
                    MatchStatus::Active,
                    Some(profile),
                )
            }
            MatchMode::Pvp => {
                let game = GameState::new_waiting(&user_id, RulesConfig::default());
                (vec![user_id], game, MatchStatus::Waiting, None)
            }
        };
        let match_doc = MatchDocument {
            _id: uuid::Uuid::new_v4().to_string(),
            status,
            players,
            invite_code: random_code(),
            state_json: serde_json::to_string(&game).map_err(AppError::internal)?,
            updated_at: Utc::now(),
            winner: None,
            mode,
            ai_profile,
        };
        self.repo.insert_match(&match_doc).await?;
        if mode == MatchMode::Pvai {
            // The AI may hold the first turn, so its clock must run before anyone connects.
            self.handle_for(&match_doc._id).await?;
        }
        Ok(match_doc)
    }

    /// Take the free seat of a waiting PvP match. Joining a match you're
    /// already in is a no-op; a full match is a 409, an unknown code a 404.
    pub async fn join_match(
        &self,
        user_id: String,
        invite_code: &str,
    ) -> Result<MatchDocument, AppError> {
        let match_doc = self.find_by_invite(invite_code).await?;
        if match_doc.seat_of(&user_id).is_some() {
            return Ok(match_doc);
        }
        if match_doc.status != MatchStatus::Waiting || match_doc.players.len() >= 2 {
            return Err(AppError::Conflict("match is full".to_string()));
        }
        let mut game = parse_state(&match_doc)?;
        reopen_legacy_waiting_game(&mut game);
        game.start_waiting_game(&user_id).map_err(|e| {
            AppError::Internal(format!("match {} cannot start: {e}", match_doc._id))
        })?;
        let state_json = serde_json::to_string(&game).map_err(AppError::internal)?;

        let Some(joined) = self
            .repo
            .claim_second_seat(invite_code, &user_id, &state_json)
            .await?
        else {
            // Lost a race: someone else (or this user, in another tab) got there first.
            let current = self.find_by_invite(invite_code).await?;
            if current.seat_of(&user_id).is_some() {
                return Ok(current);
            }
            return Err(AppError::Conflict("match is full".to_string()));
        };
        self.start_joined_match(&joined, game).await?;
        Ok(joined)
    }

    async fn find_by_invite(&self, invite_code: &str) -> Result<MatchDocument, AppError> {
        self.repo
            .find_match_by_invite(invite_code)
            .await?
            .ok_or_else(|| AppError::NotFound("match not found".to_string()))
    }

    /// Make sure an actor runs the started game's clock even if nobody is connected.
    /// A freshly spawned actor already read the joined state; an existing waiting
    /// actor adopts it from `PlayerJoined` (anything else ignores the message).
    async fn start_joined_match(
        &self,
        joined: &MatchDocument,
        game: GameState,
    ) -> Result<(), AppError> {
        let handle = self.handle_for(&joined._id).await?;
        let command = MatchCommand::PlayerJoined {
            players: joined.players.clone(),
            state: Box::new(game),
        };
        if handle.tx.send(command).await.is_err() {
            // The actor shut down; the next connection respawns it from the database.
            tracing::warn!(match_id = %joined._id, "actor gone before join notification");
        }
        Ok(())
    }

    async fn load_match(&self, match_id: &str) -> Result<MatchDocument, AppError> {
        self.repo
            .get_match(match_id)
            .await?
            .ok_or_else(|| AppError::NotFound("match not found".to_string()))
    }

    /// The stored match and the caller's seat; 403 for anyone not seated in it.
    pub async fn member_match(
        &self,
        match_id: &str,
        user_id: &str,
    ) -> Result<(MatchDocument, usize), AppError> {
        let match_doc = self.load_match(match_id).await?;
        let seat = match_doc
            .seat_of(user_id)
            .ok_or_else(|| AppError::Forbidden("not a player in this match".to_string()))?;
        Ok((match_doc, seat))
    }

    /// Match summary for a member. Never spawns an actor.
    pub async fn get_match(
        &self,
        match_id: &str,
        user_id: &str,
    ) -> Result<MatchMetadata, AppError> {
        let (match_doc, seat) = self.member_match(match_id, user_id).await?;
        Ok(match_metadata(match_doc, seat))
    }

    /// The live actor for `match_id`, spawning it from the database if needed.
    /// The spawn happens under the registry write lock so two callers can
    /// never start two actors for one match.
    pub async fn handle_for(&self, match_id: &str) -> Result<MatchHandle, AppError> {
        if let Some(handle) = self.matches.read().await.get(match_id) {
            return Ok(handle.clone());
        }
        let mut registry = self.matches.write().await;
        if let Some(handle) = registry.get(match_id) {
            return Ok(handle.clone());
        }
        // Read under the lock: a join that lands meanwhile either is already in
        // this document or will find the actor and notify it.
        let match_doc = self.load_match(match_id).await?;
        let state = parse_state(&match_doc)?;
        let (tx, rx) = mpsc::channel(COMMAND_BUFFER);
        let handle = MatchHandle { tx };
        registry.insert(match_id.to_string(), handle.clone());
        drop(registry);

        let actor = MatchActor::new(
            match_doc,
            state,
            rx,
            Arc::new(self.repo.clone()),
            self.matches.clone(),
            self.ai_service_url.clone(),
        );
        tokio::spawn(actor.run());
        Ok(handle)
    }
}

/// Waiting matches created before `GameStatus::WaitingForPlayers` existed were
/// stored as in progress with an empty second seat; treat them as waiting.
fn reopen_legacy_waiting_game(game: &mut GameState) {
    let legacy = game.status == GameStatus::InProgress && game.players[1].id.is_empty();
    if legacy {
        game.status = GameStatus::WaitingForPlayers;
        game.turn_deadline_ms = None;
    }
}

/// Decode stored game state. A corrupt document is an error, never a fresh game.
pub fn parse_state(match_doc: &MatchDocument) -> Result<GameState, AppError> {
    serde_json::from_str(&match_doc.state_json)
        .map_err(|e| AppError::Internal(format!("corrupt state for match {}: {e}", match_doc._id)))
}

/// REST view of a match for the player in `viewer_seat`, with display names only.
pub fn match_metadata(match_doc: MatchDocument, viewer_seat: usize) -> MatchMetadata {
    let players = match_doc
        .players
        .iter()
        .enumerate()
        .map(|(seat, id)| display_name(id, seat))
        .collect();
    let winner = match_doc
        .winner
        .as_deref()
        .and_then(|id| match_doc.seat_of(id).map(|seat| display_name(id, seat)));
    MatchMetadata {
        id: match_doc._id,
        status: match_doc.status,
        players,
        invite_code: match_doc.invite_code,
        updated_at: match_doc.updated_at,
        winner,
        mode: match_doc.mode,
        ai_profile: match_doc.ai_profile,
        viewer_index: viewer_seat,
    }
}

fn random_code() -> String {
    thread_rng()
        .sample_iter(&Alphanumeric)
        .take(INVITE_CODE_LENGTH)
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
    NAMES[thread_rng().gen_range(0..NAMES.len())]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn match_doc(players: &[&str], winner: Option<&str>) -> MatchDocument {
        MatchDocument {
            _id: "m1".into(),
            status: MatchStatus::Finished,
            players: players.iter().map(|p| p.to_string()).collect(),
            invite_code: "ABC123".into(),
            state_json: "{}".into(),
            updated_at: Utc::now(),
            winner: winner.map(str::to_string),
            mode: MatchMode::Pvai,
            ai_profile: Some("hard".into()),
        }
    }

    #[test]
    fn metadata_shows_display_names_not_user_ids() {
        let doc = match_doc(&["3f2a-user-uuid", "AI Falcon"], Some("3f2a-user-uuid"));
        let meta = match_metadata(doc, 0);
        assert_eq!(meta.players, vec!["Player 1", "AI Falcon"]);
        assert_eq!(meta.winner.as_deref(), Some("Player 1"));
        assert_eq!(meta.viewer_index, 0);
    }

    #[test]
    fn metadata_keeps_ai_winner_name() {
        let meta = match_metadata(match_doc(&["u1", "AI Dune"], Some("AI Dune")), 0);
        assert_eq!(meta.winner.as_deref(), Some("AI Dune"));
    }

    #[test]
    fn corrupt_state_is_an_error_not_a_new_game() {
        let doc = match_doc(&["u1"], None);
        assert!(matches!(parse_state(&doc), Err(AppError::Internal(_))));
    }

    #[test]
    fn legacy_waiting_game_can_still_be_joined() {
        let mut legacy = GameState::new("u1", "", RulesConfig::default());
        reopen_legacy_waiting_game(&mut legacy);
        assert_eq!(legacy.start_waiting_game("u2"), Ok(()));
        assert_eq!(legacy.players[1].id, "u2");
    }

    #[test]
    fn started_games_are_not_reopened() {
        let mut started = GameState::new("u1", "u2", RulesConfig::default());
        reopen_legacy_waiting_game(&mut started);
        assert_eq!(started.status, GameStatus::InProgress);
    }

    #[test]
    fn invite_codes_are_six_alphanumerics() {
        let code = random_code();
        assert_eq!(code.len(), INVITE_CODE_LENGTH);
        assert!(code.chars().all(|c| c.is_ascii_alphanumeric()));
    }
}
