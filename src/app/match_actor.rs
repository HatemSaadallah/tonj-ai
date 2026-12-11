//! One task per live match: owns the game state, applies moves in order, runs
//! the turn clock, persists progress and sends each subscriber its own view.

use crate::app::auto_move::{pick_ai_move, pick_auto_move, pick_meaningful_move};
use crate::app::chat::{
    sanitize_chat_text, ChatEntry, ChatThrottle, ReactionEvent, ReactionKind, CHAT_HISTORY_LIMIT,
    CHAT_PVP_ONLY, CHAT_RATE_LIMITED, REACTION_ON_COOLDOWN,
};
use crate::app::match_manager::{MatchCommand, Registry};
use crate::app::state::WsServerMessage;
use crate::domain::elo;
use crate::domain::rules::{display_name, now_ms, GameState, GameStatus, Move};
use crate::domain::viewer::{SeatRatings, ViewerGameState};
use crate::infra::db::{DbError, MongoRepo};
use crate::infra::models::{EloSettlement, MatchDocument, MatchMode, MatchStatus, PlayerRating};
use async_trait::async_trait;
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time::Instant;

/// How long the AI "thinks" before each move.
/// Sent to a connection whose user holds no human seat in the match.
pub const NOT_A_PLAYER: &str = "not a player in this match";

const AI_TURN_DELAY: Duration = Duration::from_secs(3);
/// Finished (or unwatched waiting) matches stay in memory this long.
const EVICTION_GRACE: Duration = Duration::from_secs(60);
/// A human seat that lets the clock run out this many times in a row forfeits.
pub const MAX_CONSECUTIVE_TIMEOUTS: u32 = 5;
/// Wait between attempts to save progress after a database failure.
const PERSIST_RETRY_DELAY: Duration = Duration::from_secs(5);
/// Recent positions remembered to stop auto-play from cycling between houses.
const FINGERPRINT_HISTORY: usize = 6;

/// Where the actor saves progress and ratings. MongoDB in production; tests use memory.
#[async_trait]
pub trait MatchStore: Send + Sync + 'static {
    async fn update_match_progress(
        &self,
        match_id: &str,
        status: MatchStatus,
        state_json: &str,
        winner: Option<&str>,
        elo: Option<&EloSettlement>,
    ) -> Result<(), DbError>;

    /// The player's rating; the default one if they have never been rated.
    async fn get_rating(&self, user_id: &str) -> Result<PlayerRating, DbError>;

    /// Count one finished match for the player and set their new rating.
    async fn record_match_rating(
        &self,
        user_id: &str,
        display_name: &str,
        new_elo: i32,
        won: bool,
    ) -> Result<PlayerRating, DbError>;
}

#[async_trait]
impl MatchStore for MongoRepo {
    async fn update_match_progress(
        &self,
        match_id: &str,
        status: MatchStatus,
        state_json: &str,
        winner: Option<&str>,
        elo: Option<&EloSettlement>,
    ) -> Result<(), DbError> {
        MongoRepo::update_match_progress(self, match_id, status, state_json, winner, elo).await
    }

    async fn get_rating(&self, user_id: &str) -> Result<PlayerRating, DbError> {
        MongoRepo::get_rating(self, user_id).await
    }

    async fn record_match_rating(
        &self,
        user_id: &str,
        display_name: &str,
        new_elo: i32,
        won: bool,
    ) -> Result<PlayerRating, DbError> {
        MongoRepo::record_match_rating(self, user_id, display_name, new_elo, won).await
    }
}

/// A player's post-match rating, computed but not yet written to the store.
#[derive(Debug, Clone)]
struct RatingUpdate {
    user_id: String,
    display_name: String,
    new_elo: i32,
    won: bool,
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
    /// Recent PvP chat, oldest first, at most `CHAT_HISTORY_LIMIT` entries.
    chat_history: VecDeque<ChatEntry>,
    chat_throttle: ChatThrottle,
    /// Ratings by seat: before the match until it is rated, after it from then on.
    player_elos: [i32; 2],
    /// Set once the result has been turned into rating changes; never reset.
    elo_applied: bool,
    elo_deltas: Option<[i32; 2]>,
    /// Rating changes still to be written to the store.
    pending_ratings: VecDeque<RatingUpdate>,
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
        let ratings = match_doc.seat_ratings();
        Self {
            elo_applied: match_doc.elo_applied,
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
            chat_history: VecDeque::with_capacity(CHAT_HISTORY_LIMIT + 1),
            chat_throttle: ChatThrottle::default(),
            player_elos: ratings.elos,
            elo_deltas: ratings.deltas,
            pending_ratings: VecDeque::new(),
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
                () = sleep_until_opt(persist_retry_at) => self.retry_save().await,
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

    /// The caller's seat, or `None` after telling the connection it has none.
    fn player_seat(&mut self, conn_id: u64, user_id: &str) -> Option<usize> {
        let seat = self.seat_of(user_id);
        if seat.is_none() {
            self.send_error(conn_id, NOT_A_PLAYER);
        }
        seat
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
            MatchCommand::ChatMessage {
                conn_id,
                user_id,
                text,
            } => self.chat_message(conn_id, &user_id, &text),
            MatchCommand::Reaction {
                conn_id,
                user_id,
                kind,
            } => self.reaction(conn_id, &user_id, kind),
            MatchCommand::PlayerJoined {
                players,
                state,
                player_elos,
            } => self.player_joined(players, *state, player_elos),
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
        if tx.try_send(snapshot).is_err() {
            return;
        }
        // History only ever fills in PvP matches.
        if !self.chat_history.is_empty() {
            let history = WsServerMessage::ChatHistory {
                messages: self.chat_history.iter().cloned().collect(),
            };
            if tx.try_send(history).is_err() {
                return;
            }
        }
        self.subscribers
            .insert(conn_id, Subscriber { viewer_index, tx });
    }

    /// The seat allowed to chat on this connection, or `None` after telling it why not.
    fn chat_seat(&mut self, conn_id: u64, user_id: &str) -> Option<usize> {
        if self.mode != MatchMode::Pvp {
            self.send_error(conn_id, CHAT_PVP_ONLY);
            return None;
        }
        self.player_seat(conn_id, user_id)
    }

    fn seat_name(&self, seat: usize) -> String {
        let player_id = self.players.get(seat).map_or("", String::as_str);
        display_name(player_id, seat)
    }

    fn chat_message(&mut self, conn_id: u64, user_id: &str, raw_text: &str) {
        let Some(seat) = self.chat_seat(conn_id, user_id) else {
            return;
        };
        let text = match sanitize_chat_text(raw_text) {
            Ok(text) => text,
            Err(rejection) => {
                self.send_error(conn_id, rejection.reason());
                return;
            }
        };
        if !self.chat_throttle.allow_chat(seat, Instant::now()) {
            self.send_error(conn_id, CHAT_RATE_LIMITED);
            return;
        }
        let entry = ChatEntry::new(seat, self.seat_name(seat), text, now_ms());
        self.chat_history.push_back(entry.clone());
        if self.chat_history.len() > CHAT_HISTORY_LIMIT {
            self.chat_history.pop_front();
        }
        self.fan_out(|_, _| WsServerMessage::ChatMessage(entry.clone()));
    }

    fn reaction(&mut self, conn_id: u64, user_id: &str, kind: ReactionKind) {
        let Some(seat) = self.chat_seat(conn_id, user_id) else {
            return;
        };
        if !self.chat_throttle.allow_reaction(seat, Instant::now()) {
            self.send_error(conn_id, REACTION_ON_COOLDOWN);
            return;
        }
        let event = ReactionEvent::new(seat, self.seat_name(seat), kind, now_ms());
        self.fan_out(|_, _| WsServerMessage::Reaction(event.clone()));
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
        let Some(seat) = self.player_seat(conn_id, user_id) else {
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
        let Some(seat) = self.player_seat(conn_id, user_id) else {
            return;
        };
        match self.state.resign(seat) {
            Ok(()) => self.commit().await,
            Err(err) => self.send_error(conn_id, &err.to_string()),
        }
    }

    fn player_joined(&mut self, players: Vec<String>, state: GameState, player_elos: [i32; 2]) {
        // Only a waiting game adopts the joined state; anything later is stale.
        if self.state.status != GameStatus::WaitingForPlayers {
            return;
        }
        self.players = players;
        self.state = state;
        self.player_elos = player_elos;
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
        match self.try_save().await {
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

    /// A retry can be the first save that manages to rate the match; players
    /// then need an update to see their rating change.
    async fn retry_save(&mut self) {
        let was_rated = self.elo_applied;
        self.save_progress().await;
        if !was_rated && self.elo_applied {
            self.version += 1;
            self.broadcast();
        }
    }

    /// Rate a newly decided match, save the match together with its rating
    /// changes, then write the players' ratings. The match is saved first so a
    /// crash in between can lose a rating update but never count one twice;
    /// retries only write the ratings that are still pending.
    async fn try_save(&mut self) -> anyhow::Result<()> {
        self.settle_elo().await?;
        self.persist().await?;
        self.flush_ratings().await?;
        Ok(())
    }

    /// Turn the result into rating changes, once per match. Does nothing until
    /// the game is finished with a winner, and nothing after the first time.
    async fn settle_elo(&mut self) -> Result<(), DbError> {
        if self.elo_applied || self.state.status != GameStatus::Finished {
            return Ok(());
        }
        let Some(winner) = self.state.winner else {
            return Ok(());
        };
        let ratings = self.human_ratings().await?;
        let deltas = self.rating_deltas(&ratings, winner);
        for (seat, rating) in ratings.into_iter().enumerate() {
            let Some(rating) = rating else {
                continue;
            };
            let new_elo = rating.elo + deltas[seat];
            self.player_elos[seat] = new_elo;
            self.pending_ratings.push_back(RatingUpdate {
                user_id: rating._id,
                display_name: rating.display_name,
                new_elo,
                won: seat == winner,
            });
        }
        self.elo_deltas = Some(deltas);
        self.elo_applied = true;
        tracing::info!(match_id = %self.match_id, ?deltas, "match rated");
        Ok(())
    }

    /// Current ratings by seat; `None` for the AI seat.
    async fn human_ratings(&self) -> Result<[Option<PlayerRating>; 2], DbError> {
        let mut ratings = [None, None];
        for (seat, slot) in ratings.iter_mut().enumerate() {
            if self.is_ai_seat(seat) {
                continue;
            }
            if let Some(user_id) = self.players.get(seat) {
                *slot = Some(self.store.get_rating(user_id).await?);
            }
        }
        Ok(ratings)
    }

    /// Rating change by seat. The AI's rating is fixed, so its change is always 0.
    fn rating_deltas(&self, ratings: &[Option<PlayerRating>; 2], winner: usize) -> [i32; 2] {
        let record = |seat: usize| {
            ratings[seat]
                .as_ref()
                .map(|rating| (rating.elo, rating.games_played))
        };
        match (self.mode, record(0), record(1)) {
            (MatchMode::Pvp, Some(first), Some(second)) => {
                let (first_delta, second_delta) = elo::update_pvp(first, second, winner);
                [first_delta, second_delta]
            }
            (MatchMode::Pvai, Some(human), _) => {
                let human_delta = elo::update_pvai(human, self.ai_profile.as_deref(), winner == 0);
                [human_delta, 0]
            }
            _ => {
                // Only a started game can finish, and starting fills both seats.
                tracing::error!(match_id = %self.match_id, "finished match is missing a player; not rated");
                [0, 0]
            }
        }
    }

    async fn flush_ratings(&mut self) -> Result<(), DbError> {
        while let Some(update) = self.pending_ratings.front() {
            self.store
                .record_match_rating(
                    &update.user_id,
                    &update.display_name,
                    update.new_elo,
                    update.won,
                )
                .await?;
            self.pending_ratings.pop_front();
        }
        Ok(())
    }

    async fn persist(&self) -> anyhow::Result<()> {
        let state_json = serde_json::to_string(&self.state)?;
        let winner = self
            .state
            .winner
            .and_then(|seat| self.players.get(seat))
            .map(String::as_str);
        let settlement = self.elo_deltas.map(|deltas| EloSettlement {
            deltas,
            player_elos: self.player_elos,
        });
        self.store
            .update_match_progress(
                &self.match_id,
                status_for(&self.state),
                &state_json,
                winner,
                settlement.as_ref(),
            )
            .await?;
        Ok(())
    }

    fn view_for(&self, viewer_index: usize) -> ViewerGameState {
        let ratings = SeatRatings {
            elos: self.player_elos,
            deltas: self.elo_deltas,
        };
        self.state.to_viewer(
            viewer_index,
            self.mode.as_str(),
            &self.invite_code,
            self.ai_profile.as_deref(),
            ratings,
        )
    }

    /// Send every subscriber its own view of the latest state.
    fn broadcast(&mut self) {
        self.fan_out(|actor, viewer_index| WsServerMessage::MatchUpdate {
            state: actor.view_for(viewer_index),
            version: actor.version,
        });
    }

    /// Send each subscriber the message built for its seat; drop connections
    /// that are gone or too far behind.
    fn fan_out(&mut self, message_for: impl Fn(&Self, usize) -> WsServerMessage) {
        let mut dead = Vec::new();
        for (&conn_id, subscriber) in &self.subscribers {
            let message = message_for(self, subscriber.viewer_index);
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
