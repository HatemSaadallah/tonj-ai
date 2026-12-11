//! Per-viewer projection of a [`GameState`]: only what a seated player may see.
//! Hidden cards (reserve below the top, the hand, waste below the top) and raw
//! user IDs never leave the server.

use super::elo::{rank_tier, DEFAULT_ELO};
use super::rules::{
    now_ms, Card, Foundation, GameEvent, GameState, GameStatus, PlayerState, RulesConfig,
    FOUNDATION_COUNT, HOUSE_COUNT,
};
use serde::{Deserialize, Serialize};

/// Prefix of seat IDs that belong to computer opponents; those names are public.
pub const AI_ID_PREFIX: &str = "AI ";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ViewerPlayerState {
    pub name: String,
    pub deck_id: u8,
    pub reserve_top: Option<Card>,
    pub reserve_count: usize,
    pub hand_count: usize,
    pub staged_hand: Option<Card>,
    pub waste_top: Option<Card>,
    pub waste_count: usize,
    pub elo: i32,
    pub rank_tier: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ViewerGameState {
    pub config: RulesConfig,
    pub status: GameStatus,
    pub turn_player: usize,
    pub winner: Option<usize>,
    pub viewer_index: usize,
    pub mode: String,
    pub invite_code: String,
    pub ai_profile: Option<String>,
    pub players: [ViewerPlayerState; 2],
    pub houses: [Vec<Card>; HOUSE_COUNT],
    pub foundations: [Foundation; FOUNDATION_COUNT],
    pub last_event: Option<GameEvent>,
    pub turn_deadline_ms: Option<u64>,
    pub server_now_ms: u64,
    /// The viewer's rating change, once the finished match has been rated.
    pub elo_delta: Option<i32>,
    /// The viewer's rating after the match, once it has been rated.
    pub new_elo: Option<i32>,
}

/// Ratings shown with a match, by seat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeatRatings {
    /// Before the match, or after it once `deltas` is set.
    pub elos: [i32; 2],
    /// Each seat's change, once the result has been rated.
    pub deltas: Option<[i32; 2]>,
}

impl SeatRatings {
    /// Both seats at the default rating, nothing settled yet.
    pub fn unrated() -> Self {
        Self {
            elos: [DEFAULT_ELO; 2],
            deltas: None,
        }
    }
}

/// Public name for the player in `seat`: AI names are shown, humans become "Player N".
pub fn display_name(player_id: &str, seat: usize) -> String {
    if player_id.starts_with(AI_ID_PREFIX) {
        player_id.to_string()
    } else {
        format!("Player {}", seat + 1)
    }
}

impl ViewerPlayerState {
    fn project(player: &PlayerState, seat: usize, elo: i32) -> Self {
        Self {
            name: display_name(&player.id, seat),
            deck_id: player.deck_id,
            reserve_top: player.reserve.last().copied(),
            reserve_count: player.reserve.len(),
            hand_count: player.hand.len(),
            staged_hand: player.staged_hand,
            waste_top: player.waste.last().copied(),
            waste_count: player.waste.len(),
            elo,
            rank_tier: rank_tier(elo).to_string(),
        }
    }
}

impl GameState {
    pub fn to_viewer(
        &self,
        viewer_index: usize,
        mode: &str,
        invite_code: &str,
        ai_profile: Option<&str>,
        ratings: SeatRatings,
    ) -> ViewerGameState {
        let viewer_elo = ratings.elos.get(viewer_index).copied();
        let viewer_delta = ratings
            .deltas
            .and_then(|deltas| deltas.get(viewer_index).copied());
        ViewerGameState {
            config: self.config.clone(),
            status: self.status.clone(),
            turn_player: self.turn_player,
            winner: self.winner,
            viewer_index,
            mode: mode.to_string(),
            invite_code: invite_code.to_string(),
            ai_profile: ai_profile.map(str::to_string),
            players: std::array::from_fn(|seat| {
                ViewerPlayerState::project(&self.players[seat], seat, ratings.elos[seat])
            }),
            houses: self.houses.clone(),
            foundations: self.foundations.clone(),
            last_event: self.last_event.clone(),
            turn_deadline_ms: self.turn_deadline_ms,
            server_now_ms: now_ms(),
            elo_delta: viewer_delta,
            new_elo: viewer_delta.and(viewer_elo),
        }
    }
}
