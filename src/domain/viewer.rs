//! Per-viewer projection of a [`GameState`]: only what a seated player may see.
//! Hidden cards (reserve below the top, the hand, waste below the top) and raw
//! user IDs never leave the server.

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
    fn project(player: &PlayerState, seat: usize) -> Self {
        Self {
            name: display_name(&player.id, seat),
            deck_id: player.deck_id,
            reserve_top: player.reserve.last().copied(),
            reserve_count: player.reserve.len(),
            hand_count: player.hand.len(),
            staged_hand: player.staged_hand,
            waste_top: player.waste.last().copied(),
            waste_count: player.waste.len(),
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
    ) -> ViewerGameState {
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
                ViewerPlayerState::project(&self.players[seat], seat)
            }),
            houses: self.houses.clone(),
            foundations: self.foundations.clone(),
            last_event: self.last_event.clone(),
            turn_deadline_ms: self.turn_deadline_ms,
            server_now_ms: now_ms(),
        }
    }
}
