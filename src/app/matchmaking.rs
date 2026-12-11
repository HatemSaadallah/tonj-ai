//! Ranked matchmaking: queued players are paired with the closest rating inside
//! a search window that widens the longer they wait. Clients join, then poll
//! `status` as a heartbeat; a player who stops polling drops out of the queue.

use crate::app::error::AppError;
use async_trait::async_trait;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;
use tokio::time::Instant;

/// Rating gap a player accepts as soon as they join.
pub const INITIAL_RANGE: i32 = 100;
/// How much the accepted gap grows for every full 10 seconds of waiting.
pub const EXPAND_PER_10S: i32 = 50;
/// The accepted gap never grows past this.
pub const MAX_RANGE: i32 = 500;
/// A queued player who has not polled for this long has left.
pub const STALE_AFTER: Duration = Duration::from_secs(20);
/// A match found for a player is kept this long for them to pick up.
pub const MATCHED_TTL: Duration = Duration::from_secs(60);

const EXPANSION_STEP_SECS: u64 = 10;

/// Largest rating gap a player accepts after waiting `wait_secs` seconds.
pub fn search_range(wait_secs: u64) -> i32 {
    let steps = i32::try_from(wait_secs / EXPANSION_STEP_SECS).unwrap_or(i32::MAX);
    let widened = INITIAL_RANGE.saturating_add(EXPAND_PER_10S.saturating_mul(steps));
    widened.min(MAX_RANGE)
}

/// Starts the match for a pair the queue found. `MatchManager` in production.
#[async_trait]
pub trait MatchCreator: Send + Sync + 'static {
    /// Seat `first` and `second` in a new running match; returns its ID.
    async fn start_ranked_match(
        &self,
        first: &QueuedPlayer,
        second: &QueuedPlayer,
    ) -> Result<String, AppError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueuedPlayer {
    pub user_id: String,
    pub display_name: String,
    pub elo: i32,
    joined_at: Instant,
    last_seen: Instant,
}

impl QueuedPlayer {
    fn wait_secs(&self, now: Instant) -> u64 {
        now.saturating_duration_since(self.joined_at).as_secs()
    }

    fn range(&self, now: Instant) -> i32 {
        search_range(self.wait_secs(now))
    }

    fn accepts(&self, other: &QueuedPlayer, now: Instant) -> bool {
        let gap = (self.elo - other.elo).abs();
        gap <= self.range(now).max(other.range(now))
    }
}

/// A match made for a player who has not picked it up yet.
#[derive(Debug, Clone)]
struct MatchedInfo {
    match_id: String,
    opponent_elo: i32,
    opponent_name: String,
    matched_at: Instant,
}

impl MatchedInfo {
    fn into_status(self) -> QueueStatus {
        QueueStatus::Matched {
            match_id: self.match_id,
            opponent_elo: self.opponent_elo,
            opponent_name: self.opponent_name,
        }
    }
}

/// What a player sees when they poll the queue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum QueueStatus {
    Idle,
    Queued {
        elo: i32,
        search_range: i32,
        wait_secs: u64,
        queue_size: usize,
    },
    Matched {
        match_id: String,
        opponent_elo: i32,
        opponent_name: String,
    },
}

#[derive(Default)]
struct QueueState {
    /// In joining order.
    queue: Vec<QueuedPlayer>,
    /// By user ID: matches made for players who were waiting, not asking.
    matched: HashMap<String, MatchedInfo>,
}

impl QueueState {
    fn prune(&mut self, now: Instant) {
        self.queue
            .retain(|player| now.saturating_duration_since(player.last_seen) < STALE_AFTER);
        self.matched
            .retain(|_, info| now.saturating_duration_since(info.matched_at) < MATCHED_TTL);
    }

    fn find(&self, user_id: &str) -> Option<&QueuedPlayer> {
        self.queue.iter().find(|player| player.user_id == user_id)
    }

    fn touch(&mut self, user_id: &str, now: Instant) -> bool {
        let entry = self
            .queue
            .iter_mut()
            .find(|player| player.user_id == user_id);
        match entry {
            Some(player) => {
                player.last_seen = now;
                true
            }
            None => false,
        }
    }

    /// The acceptable opponent with the smallest rating gap; on a tie, whoever
    /// has waited longest.
    fn closest_opponent(&self, seeker: &QueuedPlayer, now: Instant) -> Option<&QueuedPlayer> {
        self.queue
            .iter()
            .filter(|candidate| candidate.user_id != seeker.user_id)
            .filter(|candidate| seeker.accepts(candidate, now))
            .min_by_key(|candidate| ((candidate.elo - seeker.elo).abs(), candidate.joined_at))
    }

    fn queued_status(&self, player: &QueuedPlayer, now: Instant) -> QueueStatus {
        QueueStatus::Queued {
            elo: player.elo,
            search_range: player.range(now),
            wait_secs: player.wait_secs(now),
            queue_size: self.queue.len(),
        }
    }

    /// Whether `a` joined the queue before `b`.
    fn joined_before(&self, a: &str, b: &str) -> bool {
        self.queue
            .iter()
            .find(|player| player.user_id == a || player.user_id == b)
            .is_some_and(|player| player.user_id == a)
    }

    fn remove(&mut self, user_id: &str) {
        self.queue.retain(|player| player.user_id != user_id);
    }
}

pub struct MatchmakingQueue {
    state: Mutex<QueueState>,
    creator: Arc<dyn MatchCreator>,
}

impl MatchmakingQueue {
    pub fn new(creator: Arc<dyn MatchCreator>) -> Self {
        Self {
            state: Mutex::new(QueueState::default()),
            creator,
        }
    }

    /// Enter the queue (or stay in it) and look for an opponent right away.
    pub async fn join(
        &self,
        user_id: &str,
        display_name: &str,
        elo: i32,
    ) -> Result<QueueStatus, AppError> {
        let now = Instant::now();
        let mut state = self.state.lock().await;
        state.prune(now);
        if let Some(info) = state.matched.remove(user_id) {
            return Ok(info.into_status());
        }
        if !state.touch(user_id, now) {
            state.queue.push(QueuedPlayer {
                user_id: user_id.to_string(),
                display_name: display_name.to_string(),
                elo,
                joined_at: now,
                last_seen: now,
            });
        }
        self.match_or_wait(&mut state, user_id, now).await
    }

    /// Heartbeat: hands over a match made for this player, or keeps them queued
    /// and retries with their widened search range.
    pub async fn status(&self, user_id: &str) -> Result<QueueStatus, AppError> {
        let now = Instant::now();
        let mut state = self.state.lock().await;
        state.prune(now);
        if let Some(info) = state.matched.remove(user_id) {
            return Ok(info.into_status());
        }
        if !state.touch(user_id, now) {
            return Ok(QueueStatus::Idle);
        }
        self.match_or_wait(&mut state, user_id, now).await
    }

    /// Leave the queue. A match already made for this player cannot be undone,
    /// so it is handed over instead of being silently dropped.
    pub async fn leave(&self, user_id: &str) -> QueueStatus {
        let mut state = self.state.lock().await;
        state.remove(user_id);
        match state.matched.remove(user_id) {
            Some(info) => info.into_status(),
            None => QueueStatus::Idle,
        }
    }

    /// Pair `user_id` with their closest acceptable opponent, if any. The lock
    /// is held while the match is created so neither player can be paired twice;
    /// if creation fails both stay queued for the next poll.
    async fn match_or_wait(
        &self,
        state: &mut QueueState,
        user_id: &str,
        now: Instant,
    ) -> Result<QueueStatus, AppError> {
        let Some(seeker) = state.find(user_id).cloned() else {
            return Ok(QueueStatus::Idle);
        };
        let Some(opponent) = state.closest_opponent(&seeker, now).cloned() else {
            return Ok(state.queued_status(&seeker, now));
        };
        // Whoever has waited longer takes the first seat.
        let (first, second) = if state.joined_before(&opponent.user_id, &seeker.user_id) {
            (&opponent, &seeker)
        } else {
            (&seeker, &opponent)
        };
        let match_id = self.creator.start_ranked_match(first, second).await?;
        state.remove(&seeker.user_id);
        state.remove(&opponent.user_id);
        let for_opponent = MatchedInfo {
            match_id: match_id.clone(),
            opponent_elo: seeker.elo,
            opponent_name: seeker.display_name.clone(),
            matched_at: now,
        };
        state.matched.insert(opponent.user_id.clone(), for_opponent);
        tracing::info!(%match_id, seeker_elo = seeker.elo, opponent_elo = opponent.elo, "ranked pair found");
        Ok(QueueStatus::Matched {
            match_id,
            opponent_elo: opponent.elo,
            opponent_name: opponent.display_name,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use tokio::time::advance;

    /// Records each pairing as `(seat 0 id, seat 0 elo, seat 1 id, seat 1 elo)`.
    #[derive(Default)]
    struct RecordingCreator {
        pairs: std::sync::Mutex<Vec<(String, i32, String, i32)>>,
        failing: AtomicBool,
    }

    impl RecordingCreator {
        fn pairs(&self) -> Vec<(String, i32, String, i32)> {
            self.pairs.lock().unwrap().clone()
        }
    }

    #[async_trait]
    impl MatchCreator for RecordingCreator {
        async fn start_ranked_match(
            &self,
            first: &QueuedPlayer,
            second: &QueuedPlayer,
        ) -> Result<String, AppError> {
            if self.failing.load(Ordering::SeqCst) {
                return Err(AppError::Internal("database down".into()));
            }
            let mut pairs = self.pairs.lock().unwrap();
            pairs.push((
                first.user_id.clone(),
                first.elo,
                second.user_id.clone(),
                second.elo,
            ));
            Ok(format!("match-{}", pairs.len()))
        }
    }

    fn queue() -> (MatchmakingQueue, Arc<RecordingCreator>) {
        let creator = Arc::new(RecordingCreator::default());
        (MatchmakingQueue::new(creator.clone()), creator)
    }

    fn pair(
        first: &str,
        first_elo: i32,
        second: &str,
        second_elo: i32,
    ) -> (String, i32, String, i32) {
        (first.into(), first_elo, second.into(), second_elo)
    }

    fn matched(match_id: &str, opponent_elo: i32, opponent_name: &str) -> QueueStatus {
        QueueStatus::Matched {
            match_id: match_id.into(),
            opponent_elo,
            opponent_name: opponent_name.into(),
        }
    }

    fn is_queued(status: &QueueStatus) -> bool {
        matches!(status, QueueStatus::Queued { .. })
    }

    #[test]
    fn search_range_widens_every_ten_seconds_up_to_the_cap() {
        let cases = [
            (0, 100),
            (9, 100),
            (10, 150),
            (19, 150),
            (20, 200),
            (40, 300),
            (79, 450),
            (80, 500),
            (600, 500),
            (u64::MAX, 500),
        ];
        for (wait_secs, range) in cases {
            assert_eq!(search_range(wait_secs), range, "after {wait_secs}s");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn first_player_waits_in_the_queue() {
        let (queue, creator) = queue();

        let status = queue.join("a", "Guest A", 1200).await.unwrap();

        let expected = QueueStatus::Queued {
            elo: 1200,
            search_range: INITIAL_RANGE,
            wait_secs: 0,
            queue_size: 1,
        };
        assert_eq!(status, expected);
        assert!(creator.pairs().is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn similar_ratings_match_immediately() {
        let (queue, creator) = queue();
        queue.join("a", "Guest A", 1200).await.unwrap();
        advance(Duration::from_secs(2)).await;

        let joiner = queue.join("b", "Guest B", 1290).await.unwrap();

        assert_eq!(joiner, matched("match-1", 1200, "Guest A"));
        assert_eq!(creator.pairs(), vec![pair("a", 1200, "b", 1290)]);
        let waiter = queue.status("a").await.unwrap();
        assert_eq!(waiter, matched("match-1", 1290, "Guest B"));
    }

    #[tokio::test(start_paused = true)]
    async fn a_match_is_handed_over_only_once() {
        let (queue, _) = queue();
        queue.join("a", "Guest A", 1200).await.unwrap();
        queue.join("b", "Guest B", 1200).await.unwrap();

        assert!(matches!(
            queue.status("a").await.unwrap(),
            QueueStatus::Matched { .. }
        ));
        assert_eq!(queue.status("a").await.unwrap(), QueueStatus::Idle);
        assert_eq!(queue.status("b").await.unwrap(), QueueStatus::Idle);
    }

    #[tokio::test(start_paused = true)]
    async fn wide_gap_waits_until_the_window_expands() {
        let (queue, creator) = queue();
        queue.join("a", "Guest A", 1200).await.unwrap();
        queue.join("b", "Guest B", 1500).await.unwrap();

        // A 300-point gap needs a 300 range: 40 s of waiting. Both keep polling.
        for _ in 0..7 {
            advance(Duration::from_secs(5)).await;
            assert!(is_queued(&queue.status("b").await.unwrap()));
            assert!(is_queued(&queue.status("a").await.unwrap()));
        }
        assert!(creator.pairs().is_empty(), "no match before 40 s");
        let after_35s = queue.status("a").await.unwrap();
        assert_eq!(
            after_35s,
            QueueStatus::Queued {
                elo: 1200,
                search_range: 250,
                wait_secs: 35,
                queue_size: 2
            }
        );

        advance(Duration::from_secs(5)).await;
        let after_40s = queue.status("a").await.unwrap();

        assert_eq!(after_40s, matched("match-1", 1500, "Guest B"));
        assert_eq!(creator.pairs(), vec![pair("a", 1200, "b", 1500)]);
    }

    #[tokio::test(start_paused = true)]
    async fn the_wider_window_of_either_player_is_enough() {
        let (queue, creator) = queue();
        queue.join("veteran", "Guest V", 1200).await.unwrap();
        for _ in 0..4 {
            advance(Duration::from_secs(10)).await;
            queue.status("veteran").await.unwrap();
        }

        let newcomer = queue.join("new", "Guest N", 1480).await.unwrap();

        assert_eq!(newcomer, matched("match-1", 1200, "Guest V"));
        assert_eq!(creator.pairs(), vec![pair("veteran", 1200, "new", 1480)]);
    }

    #[tokio::test(start_paused = true)]
    async fn closest_rating_is_preferred_over_the_longest_waiter() {
        let (queue, creator) = queue();
        queue.join("early", "Guest E", 1130).await.unwrap();
        queue.join("close", "Guest C", 1250).await.unwrap();
        assert!(creator.pairs().is_empty(), "120 apart: no match yet");

        let seeker = queue.join("seeker", "Guest S", 1220).await.unwrap();

        assert_eq!(seeker, matched("match-1", 1250, "Guest C"));
        assert_eq!(creator.pairs(), vec![pair("close", 1250, "seeker", 1220)]);
        let left_waiting = queue.status("early").await.unwrap();
        assert!(matches!(
            left_waiting,
            QueueStatus::Queued { queue_size: 1, .. }
        ));
    }

    #[tokio::test(start_paused = true)]
    async fn equal_gaps_go_to_the_longest_waiter() {
        let (queue, creator) = queue();
        queue.join("first", "Guest F", 1100).await.unwrap();
        queue.join("second", "Guest S", 1300).await.unwrap();

        let seeker = queue.join("seeker", "Guest K", 1200).await.unwrap();

        assert_eq!(seeker, matched("match-1", 1100, "Guest F"));
        assert_eq!(creator.pairs(), vec![pair("first", 1100, "seeker", 1200)]);
    }

    #[tokio::test(start_paused = true)]
    async fn players_who_stop_polling_are_dropped() {
        let (queue, creator) = queue();
        queue.join("gone", "Guest G", 1200).await.unwrap();
        advance(STALE_AFTER).await;

        let status = queue.join("fresh", "Guest F", 1200).await.unwrap();

        assert!(matches!(status, QueueStatus::Queued { queue_size: 1, .. }));
        assert!(creator.pairs().is_empty());
        assert_eq!(queue.status("gone").await.unwrap(), QueueStatus::Idle);
    }

    #[tokio::test(start_paused = true)]
    async fn polling_keeps_a_player_queued() {
        let (queue, _) = queue();
        queue.join("a", "Guest A", 1200).await.unwrap();

        for _ in 0..6 {
            advance(STALE_AFTER - Duration::from_secs(1)).await;
            assert!(is_queued(&queue.status("a").await.unwrap()));
        }
    }

    #[tokio::test(start_paused = true)]
    async fn leaving_cancels_cleanly() {
        let (queue, creator) = queue();
        queue.join("a", "Guest A", 1200).await.unwrap();

        assert_eq!(queue.leave("a").await, QueueStatus::Idle);

        assert_eq!(queue.status("a").await.unwrap(), QueueStatus::Idle);
        let other = queue.join("b", "Guest B", 1200).await.unwrap();
        assert!(matches!(other, QueueStatus::Queued { queue_size: 1, .. }));
        assert!(creator.pairs().is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn leaving_after_being_matched_hands_over_the_match() {
        let (queue, _) = queue();
        queue.join("a", "Guest A", 1200).await.unwrap();
        queue.join("b", "Guest B", 1200).await.unwrap();

        assert_eq!(queue.leave("a").await, matched("match-1", 1200, "Guest B"));
        assert_eq!(queue.leave("a").await, QueueStatus::Idle);
    }

    #[tokio::test(start_paused = true)]
    async fn joining_twice_never_matches_a_player_with_themselves() {
        let (queue, creator) = queue();
        queue.join("a", "Guest A", 1200).await.unwrap();
        advance(Duration::from_secs(12)).await;

        let again = queue.join("a", "Guest A", 1200).await.unwrap();

        let expected = QueueStatus::Queued {
            elo: 1200,
            search_range: 150,
            wait_secs: 12,
            queue_size: 1,
        };
        assert_eq!(again, expected, "rejoining keeps the original wait");
        assert!(creator.pairs().is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn rejoining_while_matched_returns_the_match() {
        let (queue, creator) = queue();
        queue.join("a", "Guest A", 1200).await.unwrap();
        queue.join("b", "Guest B", 1200).await.unwrap();

        let again = queue.join("a", "Guest A", 1200).await.unwrap();

        assert_eq!(again, matched("match-1", 1200, "Guest B"));
        assert_eq!(creator.pairs().len(), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn unclaimed_matches_expire() {
        let (queue, _) = queue();
        queue.join("a", "Guest A", 1200).await.unwrap();
        queue.join("b", "Guest B", 1200).await.unwrap();
        advance(MATCHED_TTL).await;

        assert_eq!(queue.status("a").await.unwrap(), QueueStatus::Idle);
    }

    #[tokio::test(start_paused = true)]
    async fn failed_match_creation_keeps_both_players_queued() {
        let (queue, creator) = queue();
        queue.join("a", "Guest A", 1200).await.unwrap();
        creator.failing.store(true, Ordering::SeqCst);

        let failed = queue.join("b", "Guest B", 1200).await;

        assert!(matches!(failed, Err(AppError::Internal(_))));
        creator.failing.store(false, Ordering::SeqCst);
        let retried = queue.status("b").await.unwrap();
        assert_eq!(retried, matched("match-1", 1200, "Guest A"));
    }

    #[test]
    fn statuses_serialize_with_a_status_tag() {
        let queued = QueueStatus::Queued {
            elo: 1200,
            search_range: 150,
            wait_secs: 12,
            queue_size: 3,
        };
        assert_eq!(
            serde_json::to_value(queued).unwrap(),
            serde_json::json!({
                "status": "queued",
                "elo": 1200,
                "search_range": 150,
                "wait_secs": 12,
                "queue_size": 3
            })
        );
        assert_eq!(
            serde_json::to_value(matched("m1", 1250, "Guest B")).unwrap(),
            serde_json::json!({
                "status": "matched",
                "match_id": "m1",
                "opponent_elo": 1250,
                "opponent_name": "Guest B"
            })
        );
        assert_eq!(
            serde_json::to_value(QueueStatus::Idle).unwrap(),
            serde_json::json!({ "status": "idle" })
        );
    }
}
