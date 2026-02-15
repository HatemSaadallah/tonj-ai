//! State and action encoding for the Tonj neural network.

use crate::domain::rules::{Card, GameState, GameStatus, Move, ZoneTarget};
use std::f32;

/// Number of input features (state vector size).
/// 8*19 + 8*19 + 3*19 + 3 + 2*19 + 2 + 1 + 1 = 152+152+57+3+38+2+1+1 = 406
pub const STATE_DIM: usize = 406;

/// Action vocabulary size: Draw(1) + Resign(1) + Discard(104) + Play(104*18).
pub const ACTION_VOCAB_SIZE: usize = 2 + 104 + 104 * 18;

/// Card index 0..104: suit*26 + (rank-1)*2 + deck_id.
pub fn card_to_index(card: Card) -> usize {
    let s = card.suit as u8 as usize;
    let r = (card.rank as u8 as usize).saturating_sub(1);
    let d = card.deck_id as usize;
    s * 26 + r * 2 + d.min(1)
}

/// Encode one card: 4 (suit) + 13 (rank) + 2 (deck_id) = 19 dims.
fn encode_card(card: Option<Card>, out: &mut [f32], offset: usize) {
    let dims = 19;
    let span = offset..(offset + dims);
    for i in span.clone() {
        out[i] = 0.0;
    }
    if let Some(c) = card {
        out[offset + c.suit as u8 as usize] = 1.0;
        out[offset + 4 + (c.rank as u8 as usize).saturating_sub(1)] = 1.0;
        out[offset + 4 + 13 + c.deck_id.min(1) as usize] = 1.0;
    }
}

/// Encode game state into a flat feature vector of size STATE_DIM.
/// Encodes from the perspective of the current player (turn_player).
pub fn encode_state(state: &GameState) -> Vec<f32> {
    let mut out = vec![0.0f32; STATE_DIM];
    let mut i = 0;

    // 8 foundations: top card each (19 dims) = 152
    for f in &state.foundations {
        let top = f.cards.last().copied();
        encode_card(top, &mut out, i);
        i += 19;
    }

    // 8 houses: top card each (19 dims) = 152
    for h in &state.houses {
        let top = h.last().copied();
        encode_card(top, &mut out, i);
        i += 19;
    }

    // Current player (turn_player) and opponent
    let cur = state.turn_player;
    let opp = 1 - cur;
    let me = &state.players[cur];
    let other = &state.players[opp];

    // My reserve top, waste top, staged (19*3 = 57)
    encode_card(me.reserve.last().copied(), &mut out, i);
    i += 19;
    encode_card(me.waste.last().copied(), &mut out, i);
    i += 19;
    encode_card(me.staged_hand, &mut out, i);
    i += 19;

    // My counts: hand, reserve, waste (normalized to 0..1)
    out[i] = me.hand.len() as f32 / 52.0;
    i += 1;
    out[i] = me.reserve.len() as f32 / 13.0;
    i += 1;
    out[i] = me.waste.len() as f32 / 52.0;
    i += 1;

    // Opponent reserve top, waste top (19*2 = 38)
    encode_card(other.reserve.last().copied(), &mut out, i);
    i += 19;
    encode_card(other.waste.last().copied(), &mut out, i);
    i += 19;

    // Opponent counts (partial)
    out[i] = other.reserve.len() as f32 / 13.0;
    i += 1;
    out[i] = other.waste.len() as f32 / 52.0;
    i += 1;

    // Turn (redundant but useful)
    out[i] = state.turn_player as f32;
    i += 1;

    // Status
    out[i] = if matches!(state.status, GameStatus::InProgress) {
        1.0
    } else {
        0.0
    };
    i += 1;

    // Pad to STATE_DIM if needed
    while i < STATE_DIM {
        out[i] = 0.0;
        i += 1;
    }

    out
}

/// Map a move to an action index in [0, ACTION_VOCAB_SIZE).
pub fn move_to_action_index(mv: &Move) -> Option<usize> {
    match mv {
        Move::DrawFromHand => Some(0),
        Move::Resign => Some(1),
        Move::DiscardToWaste { card } => {
            let idx = 2 + card_to_index(*card);
            if idx < ACTION_VOCAB_SIZE {
                Some(idx)
            } else {
                None
            }
        }
        Move::Play { card, target } => {
            let c = card_to_index(*card);
            let t = match target {
                ZoneTarget::Foundation { index } => *index,
                ZoneTarget::House { index } => 8 + index,
                ZoneTarget::OpponentReserve { .. } => 16,
                ZoneTarget::OpponentWaste { .. } => 17,
            };
            if t < 18 && c < 104 {
                let idx = 2 + 104 + c * 18 + t;
                if idx < ACTION_VOCAB_SIZE {
                    return Some(idx);
                }
            }
            None
        }
    }
}

/// Build a legal move mask for the given state.
pub fn legal_move_mask(state: &GameState) -> Vec<bool> {
    let mut mask = vec![false; ACTION_VOCAB_SIZE];
    let legal = state.legal_moves(state.turn_player);
    for mv in &legal {
        if let Some(idx) = move_to_action_index(mv) {
            mask[idx] = true;
        }
    }
    mask
}

/// Convert action index to a Move. Requires the legal moves to find the actual card/target.
pub fn action_index_to_move(idx: usize, state: &GameState) -> Option<Move> {
    let legal = state.legal_moves(state.turn_player);
    if legal.is_empty() {
        return None;
    }
    if idx >= ACTION_VOCAB_SIZE {
        return None;
    }
    if idx == 0 {
        return legal.iter().find(|m| matches!(m, Move::DrawFromHand)).cloned();
    }
    if idx == 1 {
        return legal.iter().find(|m| matches!(m, Move::Resign)).cloned();
    }
    if idx < 2 + 104 {
        let card_idx = idx - 2;
        return legal.iter().find(|m| {
            if let Move::DiscardToWaste { card } = m {
                card_to_index(*card) == card_idx
            } else {
                false
            }
        }).cloned();
    }
    let play_base = 2 + 104;
    let rel = idx - play_base;
    let c = rel / 18;
    let t = rel % 18;
    legal.iter().find(|m| {
        if let Move::Play { card, target } = m {
            card_to_index(*card) == c && target_offset(target) == Some(t)
        } else {
            false
        }
    }).cloned()
}

fn target_offset(target: &ZoneTarget) -> Option<usize> {
    match target {
        ZoneTarget::Foundation { index } => Some(*index),
        ZoneTarget::House { index } => Some(8 + index),
        ZoneTarget::OpponentReserve { .. } => Some(16),
        ZoneTarget::OpponentWaste { .. } => Some(17),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_card_index() {
        let c = Card {
            suit: Suit::Clubs,
            rank: Rank::Ace,
            deck_id: 0,
        };
        assert!(card_to_index(c) < 104);
    }

    #[test]
    fn test_encode_state_dim() {
        let state = crate::domain::rules::GameState::new(
            "a",
            "b",
            crate::domain::rules::RulesConfig::default(),
        );
        let v = encode_state(&state);
        assert_eq!(v.len(), STATE_DIM);
    }
}
