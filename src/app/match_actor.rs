//! One task per live match: owns the game state, applies moves in order, runs
//! the turn clock, persists progress and sends each subscriber its own view.

use crate::app::auto_move::{pick_ai_move, pick_auto_move, pick_meaningful_move};
use crate::app::match_manager::{MatchCommand, Registry};
use crate::app::state::WsServerMessage;
use crate::domain::rules::{now_ms, GameState, GameStatus, Move};
use crate::domain::viewer::ViewerGameState;
use crate::infra::db::{DbError, MongoRepo};
use crate::infra::models::{MatchDocument, MatchMode, MatchStatus};
use async_trait::async_trait;
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time::Instant;

/// How long the AI "thinks" before each move.
const AI_TURN_DELAY: Duration = Duration::from_secs(3);
/// Finished (or unwatched waiting) matches stay in memory this long.
const EVICTION_GRACE: Duration = Duration::from_secs(60);
/// A human seat that lets the clock run out this many times in a row forfeits.
pub const MAX_CONSECUTIVE_TIMEOUTS: u32 = 5;
/// Wait between attempts to save progress after a database failure.
const PERSIST_RETRY_DELAY: Duration = Duration::from_secs(5);
/// Recent positions remembered to stop auto-play from cycling between houses.
const FINGERPRINT_HISTORY: usize = 6;

/// Where the actor saves progress. MongoDB in production; tests use memory.
#[async_trait]
pub trait MatchStore: Send + Sync + 'static {
    async fn update_match_progress(
        &self,
        match_id: &str,
        status: MatchStatus,
        state_json: &str,
        winner: Option<&str>,
    ) -> Result<(), DbError>;
}

#[async_trait]
impl MatchStore for MongoRepo {
    async fn update_match_progress(
        &self,
        match_id: &str,
        status: MatchStatus,
        state_json: &str,
        winner: Option<&str>,
    ) -> Result<(), DbError> {
        MongoRepo::update_match_progress(self, match_id, status, state_json, winner).await
    }
}

struct Subscriber {
    viewer_index: usize,
    tx: mpsc::Sender<WsServerMessage>,
}

pub struct MatchActor {
    match_id: String,
    mode: MatchMode,
    invite_code: String,
    ai_profile: Option<String>,
    players: Vec<String>,
    state: GameState,
    rx: mpsc::Receiver<MatchCommand>,
    store: Arc<dyn MatchStore>,
    registry: Registry,
    ai_service_url: Option<String>,
    subscribers: HashMap<u64, Subscriber>,
    version: u64,
    recent_fingerprints: VecDeque<String>,
    consecutive_timeouts: [u32; 2],
    evict_at: Option<Instant>,
    /// Set while the latest state is not yet in the database.
    persist_retry_at: Option<Instant>,
}

async fn sleep_until_opt(deadline: Option<Instant>) {
    match deadline {
        Some(deadline) => tokio::time::sleep_until(deadline).await,
        None => std::future::pending().await,
    }
}

pub fn status_for(state: &GameState) -> MatchStatus {
    match state.status {
        GameStatus::WaitingForPlayers => MatchStatus::Waiting,
        GameStatus::InProgress => MatchStatus::Active,
        GameStatus::Finished => MatchStatus::Finished,
    }
}

impl MatchActor {
    pub fn new(
        match_doc: MatchDocument,
        state: GameState,
        rx: mpsc::Receiver<MatchCommand>,
        store: Arc<dyn MatchStore>,
        registry: Registry,
        ai_service_url: Option<String>,
    ) -> Self {
        Self {
            match_id: match_doc._id,
            mode: match_doc.mode,
            invite_code: match_doc.invite_code,
            ai_profile: match_doc.ai_profile,
            players: match_doc.players,
            state,
            rx,
            store,
            registry,
            ai_service_url,
            subscribers: HashMap::new(),
            version: 0,
            recent_fingerprints: VecDeque::with_capacity(FINGERPRINT_HISTORY + 1),
            consecutive_timeouts: [0; 2],
            evict_at: None,
            persist_retry_at: None,
        }
    }

    pub async fn run(mut self) {
        self.prepare_clock_after_load();
        loop {
            self.update_eviction();
            let turn_deadline = self.turn_deadline();
            let evict_at = self.evict_at;
            let persist_retry_at = self.persist_retry_at;
            // Unbiased: a flood of commands must not starve the clock or eviction.
            tokio::select! {
                command = self.rx.recv() => match command {
                    Some(command) => self.handle_command(command).await,
                    None => break,
                },
                () = sleep_until_opt(turn_deadline) => self.on_turn_timeout().await,
                () = sleep_until_opt(persist_retry_at) => self.save_progress().await,
                () = sleep_until_opt(evict_at) => break,
            }
        }
        self.registry.write().await.remove(&self.match_id);
        tracing::info!(match_id = %self.match_id, "match actor stopped");
    }

    fn is_ai_seat(&self, seat: usize) -> bool {
        self.mode == MatchMode::Pvai && seat == 1
    }

    fn seat_of(&self, user_id: &str) -> Option<usize> {
        self.players
            .iter()
            .position(|id| id == user_id)
            .filter(|&seat| !self.is_ai_seat(seat))
    }

    /// After a restart the stored deadline may be long gone; give the human a
    /// fresh clock instead of auto-playing for them the moment we load.
    fn prepare_clock_after_load(&mut self) {
        if self.state.status != GameStatus::InProgress {
            return;
        }
        let expired = self.state.turn_deadline_ms.is_none_or(|d| d <= now_ms());
        if expired {
            self.state.reset_deadline();
        }
        self.arm_ai_delay();
    }

    /// On the AI's turn, replace the human-length clock with the AI's think time.
    fn arm_ai_delay(&mut self) {
        let ai_to_move =
            self.state.status == GameStatus::InProgress && self.is_ai_seat(self.state.turn_player);
        if ai_to_move {
            let delay_ms = u64::try_from(AI_TURN_DELAY.as_millis()).unwrap_or(u64::MAX);
            self.state.turn_deadline_ms = Some(now_ms() + delay_ms);
        }
    }

    /// The turn clock as a tokio instant; none unless the game is running.
    fn turn_deadline(&self) -> Option<Instant> {
        if self.state.status != GameStatus::InProgress {
            return None;
        }
        let deadline_ms = self.state.turn_deadline_ms?;
        let remaining = Duration::from_millis(deadline_ms.saturating_sub(now_ms()));
        Some(Instant::now() + remaining)
    }

    fn update_eviction(&mut self) {
        let idle = match self.state.status {
            GameStatus::Finished => true,
            GameStatus::WaitingForPlayers => self.subscribers.is_empty(),
            GameStatus::InProgress => false,
        };
        // Never drop the only copy of unsaved progress.
        let idle = idle && self.persist_retry_at.is_none();
        if !idle {
            self.evict_at = None;
        } else if self.evict_at.is_none() {
            self.evict_at = Some(Instant::now() + EVICTION_GRACE);
        }
    }

    async fn handle_command(&mut self, command: MatchCommand) {
        match command {
            MatchCommand::Subscribe {
                conn_id,
                user_id,
                viewer_index,
                tx,
            } => self.subscribe(conn_id, &user_id, viewer_index, tx),
            MatchCommand::Unsubscribe { conn_id } => {
                self.subscribers.remove(&conn_id);
            }
            MatchCommand::PlayerMove {
                conn_id,
                user_id,
                mv,
            } => self.player_move(conn_id, &user_id, mv).await,
            MatchCommand::Resign { conn_id, user_id } => self.resign(conn_id, &user_id).await,
            MatchCommand::PlayerJoined { players, state } => self.player_joined(players, *state),
        }
    }

    fn subscribe(
        &mut self,
        conn_id: u64,
        user_id: &str,
        viewer_index: usize,
        tx: mpsc::Sender<WsServerMessage>,
    ) {
        tracing::info!(match_id = %self.match_id, user_id = %user_id, conn_id, "subscriber joined");
        let snapshot = WsServerMessage::MatchState(self.view_for(viewer_index));
        if tx.try_send(snapshot).is_ok() {
            self.subscribers
                .insert(conn_id, Subscriber { viewer_index, tx });
        }
    }

    fn send_error(&mut self, conn_id: u64, reason: &str) {
        let Some(subscriber) = self.subscribers.get(&conn_id) else {
            return;
        };
        if subscriber
            .tx
            .try_send(WsServerMessage::error(reason))
            .is_err()
        {
            self.subscribers.remove(&conn_id);
        }
    }

    async fn player_move(&mut self, conn_id: u64, user_id: &str, mv: Move) {
        let Some(seat) = self.seat_of(user_id) else {
            self.send_error(conn_id, "not a player in this match");
            return;
        };
        if self.state.status != GameStatus::InProgress {
            self.send_error(conn_id, "match is not in progress");
            return;
        }
        if seat != self.state.turn_player {
            self.send_error(conn_id, "not your turn");
            return;
        }
        if let Err(err) = self.state.apply_move(seat, mv) {
            tracing::debug!(match_id = %self.match_id, seat, error = %err, "move rejected");
            self.send_error(conn_id, &err.to_string());
            return;
        }
        self.consecutive_timeouts[seat] = 0;
        if self.state.turn_player != seat {
            self.recent_fingerprints.clear();
        }
        self.commit().await;
    }

    async fn resign(&mut self, conn_id: u64, user_id: &str) {
        let Some(seat) = self.seat_of(user_id) else {
            self.send_error(conn_id, "not a player in this match");
            return;
        };
        match self.state.resign(seat) {
            Ok(()) => self.commit().await,
            Err(err) => self.send_error(conn_id, &err.to_string()),
        }
    }

    fn player_joined(&mut self, players: Vec<String>, state: GameState) {
        // Only a waiting game adopts the joined state; anything later is stale.
        if self.state.status != GameStatus::WaitingForPlayers {
            return;
        }
        self.players = players;
        self.state = state;
        self.arm_ai_delay();
        self.version += 1;
        self.broadcast();
    }

    async fn on_turn_timeout(&mut self) {
        if self.state.status != GameStatus::InProgress {
            return;
        }
        let seat = self.state.turn_player;
        let is_ai = self.is_ai_seat(seat);
        if !is_ai {
            self.consecutive_timeouts[seat] += 1;
            if self.consecutive_timeouts[seat] >= MAX_CONSECUTIVE_TIMEOUTS {
                tracing::info!(match_id = %self.match_id, seat, "seat abandoned the match; forfeiting");
                if let Err(err) = self.state.resign(seat) {
                    tracing::error!(match_id = %self.match_id, error = %err, "forfeit failed");
                }
                self.commit().await;
                return;
            }
        }
        let legal = self.state.legal_moves(seat);
        if legal.is_empty() {
            self.state.force_end_turn();
            self.recent_fingerprints.clear();
            self.commit().await;
            return;
        }
        let picked = if is_ai {
            let profile = self.ai_profile.as_deref().unwrap_or_default();
            pick_ai_move(&self.state, seat, profile, self.ai_service_url.as_deref()).await
        } else {
            pick_auto_move(&self.state, seat)
        };
        let mv = picked.unwrap_or_else(|| legal[0].clone());
        self.apply_auto_move(seat, mv, &legal);
        self.commit().await;
    }

    /// Apply a timer-driven move, steering away from positions seen earlier this
    /// turn. Always changes the clock, so the timer can't spin on a stale deadline.
    fn apply_auto_move(&mut self, seat: usize, mv: Move, legal: &[Move]) {
        let mv = if self.would_cycle(seat, &mv) {
            match pick_meaningful_move(legal, &self.state, seat) {
                Some(progress) => progress,
                None => {
                    tracing::info!(match_id = %self.match_id, seat, "auto-play cycle; passing turn");
                    self.recent_fingerprints.clear();
                    self.state.force_end_turn();
                    return;
                }
            }
        } else {
            mv
        };
        if let Err(err) = self.state.apply_move(seat, mv.clone()) {
            tracing::error!(match_id = %self.match_id, error = %err, mv = ?mv, "auto-play move rejected; passing turn");
            self.recent_fingerprints.clear();
            self.state.force_end_turn();
            return;
        }
        if self.state.turn_player != seat {
            self.recent_fingerprints.clear();
            return;
        }
        self.recent_fingerprints
            .push_back(self.state.loop_fingerprint());
        if self.recent_fingerprints.len() > FINGERPRINT_HISTORY {
            self.recent_fingerprints.pop_front();
        }
    }

    fn would_cycle(&self, seat: usize, mv: &Move) -> bool {
        let mut trial = self.state.clone();
        if trial.apply_move(seat, mv.clone()).is_err() || trial.turn_player != seat {
            return false;
        }
        self.recent_fingerprints.contains(&trial.loop_fingerprint())
    }

    /// Persist, then broadcast. If the save fails, the actor keeps retrying and
    /// stays in memory until it succeeds.
    async fn commit(&mut self) {
        self.arm_ai_delay();
        self.version += 1;
        self.save_progress().await;
        self.broadcast();
    }

    async fn save_progress(&mut self) {
        match self.persist().await {
            Ok(()) => {
                if self.persist_retry_at.take().is_some() {
                    tracing::info!(match_id = %self.match_id, "match state saved after earlier failure");
                }
            }
            Err(err) => {
                tracing::error!(match_id = %self.match_id, error = %err, "failed to persist match state; will retry");
                self.persist_retry_at = Some(Instant::now() + PERSIST_RETRY_DELAY);
            }
        }
    }

    async fn persist(&self) -> anyhow::Result<()> {
        let state_json = serde_json::to_string(&self.state)?;
        let winner = self
            .state
            .winner
            .and_then(|seat| self.players.get(seat))
            .map(String::as_str);
        self.store
            .update_match_progress(&self.match_id, status_for(&self.state), &state_json, winner)
            .await?;
        Ok(())
    }

    fn view_for(&self, viewer_index: usize) -> ViewerGameState {
        self.state.to_viewer(
            viewer_index,
            self.mode.as_str(),
            &self.invite_code,
            self.ai_profile.as_deref(),
        )
    }

    /// Send every subscriber its own view; drop connections that are gone or too far behind.
    fn broadcast(&mut self) {
        let mut dead = Vec::new();
        for (&conn_id, subscriber) in &self.subscribers {
            let message = WsServerMessage::MatchUpdate {
                state: self.view_for(subscriber.viewer_index),
                version: self.version,
            };
            if subscriber.tx.try_send(message).is_err() {
                dead.push(conn_id);
            }
        }
        for conn_id in dead {
            tracing::info!(match_id = %self.match_id, conn_id, "dropping unresponsive subscriber");
            self.subscribers.remove(&conn_id);
        }
    }
}

#[cfg(test)]
mod tests;
