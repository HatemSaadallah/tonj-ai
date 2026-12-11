//! Ranked play over HTTP: the matchmaking queue and the leaderboard.
//! Responses carry display names only, never other players' user IDs.

use crate::app::auth;
use crate::app::error::AppError;
use crate::app::matchmaking::QueueStatus;
use crate::app::rate_limit::Endpoint;
use crate::app::state::{AppState, UserId};
use crate::domain::elo::rank_tier;
use crate::infra::models::PlayerRating;
use axum::extract::{ConnectInfo, State};
use axum::http::HeaderMap;
use axum::{Extension, Json};
use serde::Serialize;
use std::net::SocketAddr;

/// Players listed on the leaderboard.
const LEADERBOARD_SIZE: i64 = 50;

/// A player's rating and record as clients see it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RatingSummary {
    pub elo: i32,
    pub rank_tier: &'static str,
    pub games_played: u32,
    pub wins: u32,
    pub losses: u32,
}

impl From<&PlayerRating> for RatingSummary {
    fn from(rating: &PlayerRating) -> Self {
        Self {
            elo: rating.elo,
            rank_tier: rank_tier(rating.elo),
            games_played: rating.games_played,
            wins: rating.wins,
            losses: rating.losses,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LeaderboardEntry {
    /// Players with the same rating and game count share a rank.
    pub rank: u64,
    pub display_name: String,
    /// Marks the caller's own row.
    pub is_me: bool,
    #[serde(flatten)]
    pub rating: RatingSummary,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LeaderboardMe {
    /// `None` until the caller has finished a match.
    pub rank: Option<u64>,
    pub display_name: String,
    #[serde(flatten)]
    pub rating: RatingSummary,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Leaderboard {
    pub entries: Vec<LeaderboardEntry>,
    pub me: LeaderboardMe,
}

/// `POST /api/matchmaking/join`: queue at the caller's current rating.
pub async fn join_queue(
    State(state): State<AppState>,
    Extension(UserId(user_id)): Extension<UserId>,
    peer: Option<ConnectInfo<SocketAddr>>,
    headers: HeaderMap,
) -> Result<Json<QueueStatus>, AppError> {
    // Joining can create a match, so it shares the match-creation budget.
    auth::check_rate_limit(&state, Endpoint::CreateMatch, &headers, peer).await?;
    let rating = state.db.get_rating(&user_id).await?;
    let status = state
        .matchmaking
        .join(&user_id, &rating.display_name, rating.elo)
        .await?;
    Ok(Json(status))
}

/// `GET /api/matchmaking/status`: heartbeat while queued; reports a found match.
pub async fn queue_status(
    State(state): State<AppState>,
    Extension(UserId(user_id)): Extension<UserId>,
) -> Result<Json<QueueStatus>, AppError> {
    Ok(Json(state.matchmaking.status(&user_id).await?))
}

/// `POST /api/matchmaking/leave`.
pub async fn leave_queue(
    State(state): State<AppState>,
    Extension(UserId(user_id)): Extension<UserId>,
) -> Json<QueueStatus> {
    Json(state.matchmaking.leave(&user_id).await)
}

/// `GET /api/leaderboard`: the top players plus the caller's own standing.
pub async fn leaderboard(
    State(state): State<AppState>,
    Extension(UserId(user_id)): Extension<UserId>,
) -> Result<Json<Leaderboard>, AppError> {
    let top = state.db.top_ratings(LEADERBOARD_SIZE).await?;
    let mine = state.db.get_rating(&user_id).await?;
    let my_rank = if mine.games_played > 0 {
        Some(state.db.rank_of_rating(mine.elo, mine.games_played).await?)
    } else {
        None
    };
    let me = LeaderboardMe {
        rank: my_rank,
        rating: RatingSummary::from(&mine),
        display_name: mine.display_name,
    };
    let entries = leaderboard_entries(top, &user_id);
    Ok(Json(Leaderboard { entries, me }))
}

/// Number `ratings` (already in leaderboard order) with shared ranks for exact
/// ties, skipping the places the tie used ("1, 2, 2, 4").
pub fn leaderboard_entries(ratings: Vec<PlayerRating>, viewer_id: &str) -> Vec<LeaderboardEntry> {
    let mut entries: Vec<LeaderboardEntry> = Vec::with_capacity(ratings.len());
    for (position, rating) in (1u64..).zip(ratings) {
        let ties_previous = entries.last().is_some_and(|previous| {
            previous.rating.elo == rating.elo && previous.rating.games_played == rating.games_played
        });
        let rank = match entries.last() {
            Some(previous) if ties_previous => previous.rank,
            _ => position,
        };
        entries.push(LeaderboardEntry {
            rank,
            is_me: rating._id == viewer_id,
            rating: RatingSummary::from(&rating),
            display_name: rating.display_name,
        });
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn rating(user_id: &str, elo: i32, games_played: u32) -> PlayerRating {
        PlayerRating {
            _id: user_id.into(),
            display_name: format!("name-{user_id}"),
            elo,
            games_played,
            wins: games_played / 2,
            losses: games_played - games_played / 2,
            updated_at: Utc::now(),
        }
    }

    fn ranks(entries: &[LeaderboardEntry]) -> Vec<u64> {
        entries.iter().map(|entry| entry.rank).collect()
    }

    #[test]
    fn entries_are_numbered_in_order() {
        let ratings = vec![
            rating("a", 1700, 9),
            rating("b", 1500, 9),
            rating("c", 1300, 9),
        ];
        assert_eq!(ranks(&leaderboard_entries(ratings, "x")), vec![1, 2, 3]);
    }

    #[test]
    fn exact_ties_share_a_rank_and_skip_the_next() {
        let ratings = vec![
            rating("a", 1700, 9),
            rating("b", 1500, 9),
            rating("c", 1500, 9),
            rating("d", 1400, 9),
        ];
        assert_eq!(ranks(&leaderboard_entries(ratings, "x")), vec![1, 2, 2, 4]);
    }

    #[test]
    fn same_rating_with_more_games_ranks_higher() {
        let ratings = vec![rating("a", 1500, 30), rating("b", 1500, 4)];
        assert_eq!(ranks(&leaderboard_entries(ratings, "x")), vec![1, 2]);
    }

    #[test]
    fn entries_show_names_and_mark_the_viewer_without_user_ids() {
        let ratings = vec![rating("u-1", 1350, 4), rating("u-2", 1250, 2)];

        let entries = leaderboard_entries(ratings, "u-2");

        assert!(!entries[0].is_me);
        assert!(entries[1].is_me);
        assert_eq!(entries[1].display_name, "name-u-2");
        let wire = serde_json::to_string(&entries).unwrap();
        assert!(!wire.contains("\"u-1\"") && !wire.contains("\"u-2\""));
    }

    #[test]
    fn entries_flatten_the_rating_summary() {
        let entries = leaderboard_entries(vec![rating("a", 1550, 4)], "a");
        assert_eq!(
            serde_json::to_value(&entries[0]).unwrap(),
            serde_json::json!({
                "rank": 1,
                "display_name": "name-a",
                "is_me": true,
                "elo": 1550,
                "rank_tier": "Master",
                "games_played": 4,
                "wins": 2,
                "losses": 2,
            })
        );
    }
}
