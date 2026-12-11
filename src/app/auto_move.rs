//! Move selection for the AI seat and for players whose turn timer ran out.

use crate::domain::rules::{GameState, Move, ZoneTarget};
use serde::Deserialize;
use std::sync::OnceLock;
use std::time::Duration;

static HTTP_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

const AI_REQUEST_TIMEOUT: Duration = Duration::from_secs(2);

type MovePredicate<'a> = &'a dyn Fn(&Move) -> bool;

/// The first move satisfying the earliest predicate in priority order.
fn first_by_priority(moves: &[Move], priorities: &[MovePredicate<'_>]) -> Option<Move> {
    priorities
        .iter()
        .find_map(|matches| moves.iter().find(|m| matches(m)))
        .cloned()
}

fn is_foundation(mv: &Move) -> bool {
    matches!(
        mv,
        Move::Play {
            target: ZoneTarget::Foundation { .. },
            ..
        }
    )
}

fn is_house(mv: &Move) -> bool {
    matches!(
        mv,
        Move::Play {
            target: ZoneTarget::House { .. },
            ..
        }
    )
}

fn is_any_play(mv: &Move) -> bool {
    matches!(mv, Move::Play { .. })
}

fn is_flip(mv: &Move) -> bool {
    matches!(mv, Move::FlipWasteIntoHand)
}

fn is_draw(mv: &Move) -> bool {
    matches!(mv, Move::DrawFromHand)
}

fn is_discard(mv: &Move) -> bool {
    matches!(mv, Move::DiscardToWaste { .. })
}

fn plays_reserve_top(state: &GameState, player: usize) -> impl Fn(&Move) -> bool {
    let reserve_top = state.players[player].reserve.last().copied();
    move |mv| matches!(mv, Move::Play { card, .. } if Some(*card) == reserve_top)
}

fn plays_staged_card(state: &GameState, player: usize) -> impl Fn(&Move) -> bool {
    let staged = state.players[player].staged_hand;
    move |mv| matches!(mv, Move::Play { card, .. } if Some(*card) == staged)
}

/// Heuristic auto-play: emptying the reserve first, then foundations, then anything.
pub fn pick_auto_move(state: &GameState, player: usize) -> Option<Move> {
    let moves = state.legal_moves(player);
    let from_reserve = plays_reserve_top(state, player);
    let reserve_to_foundation = |m: &Move| from_reserve(m) && is_foundation(m);
    first_by_priority(
        &moves,
        &[
            &reserve_to_foundation,
            &is_foundation,
            &from_reserve,
            &is_any_play,
            &is_flip,
            &is_draw,
            &is_discard,
        ],
    )
}

/// A move that makes progress (reserve, foundation, hand, discard) rather than
/// shuffling between houses. Used to break out of a detected state cycle.
pub fn pick_meaningful_move(legal: &[Move], state: &GameState, player: usize) -> Option<Move> {
    let from_reserve = plays_reserve_top(state, player);
    let from_staged = plays_staged_card(state, player);
    let reserve_to_foundation = |m: &Move| from_reserve(m) && is_foundation(m);
    let reserve_off_houses = |m: &Move| from_reserve(m) && !is_house(m);
    first_by_priority(
        legal,
        &[
            &reserve_to_foundation,
            &is_foundation,
            &reserve_off_houses,
            &is_flip,
            &is_draw,
            &is_discard,
            &from_reserve,
            &from_staged,
        ],
    )
}

/// Ask the Python AI service (when configured) for a move, falling back to the
/// local heuristic. A foundation play always wins so the AI never gets Tonj'd.
pub async fn pick_ai_move(
    state: &GameState,
    player: usize,
    ai_profile: &str,
    ai_service_url: Option<&str>,
) -> Option<Move> {
    let legal = state.legal_moves(player);
    if legal.is_empty() {
        return None;
    }
    let suggested = match ai_service_url {
        Some(url) => call_python_ai(url, state, player, ai_profile, &legal).await,
        None => None,
    };
    let chosen = suggested.or_else(|| pick_auto_move(state, player))?;
    if is_foundation(&chosen) {
        return Some(chosen);
    }
    Some(
        legal
            .iter()
            .find(|m| is_foundation(m))
            .cloned()
            .unwrap_or(chosen),
    )
}

#[derive(Deserialize)]
struct AiMoveResponse {
    move_index: usize,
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
            .timeout(AI_REQUEST_TIMEOUT)
            .build()
            .unwrap_or_default()
    });
    let url = format!("{}/move", base_url.trim_end_matches('/'));
    let body = serde_json::json!({
        "state": state,
        "player": player,
        "ai_profile": ai_profile,
        "legal_moves": legal,
    });
    let response = match client.post(&url).json(&body).send().await {
        Ok(response) => response,
        Err(err) => {
            tracing::warn!(error = %err, "AI service unreachable; using heuristic");
            return None;
        }
    };
    if !response.status().is_success() {
        tracing::warn!(status = %response.status(), "AI service error; using heuristic");
        return None;
    }
    match response.json::<AiMoveResponse>().await {
        Ok(reply) => legal.get(reply.move_index).cloned(),
        Err(err) => {
            tracing::warn!(error = %err, "AI service sent an unreadable reply; using heuristic");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::rules::{
        Card, Foundation, GameStatus, PlayerState, Rank, RulesConfig, Suit,
    };

    fn card(suit: Suit, rank: Rank) -> Card {
        Card {
            suit,
            rank,
            deck_id: 0,
        }
    }

    fn player(reserve: Vec<Card>, hand: Vec<Card>) -> PlayerState {
        PlayerState {
            id: "p".into(),
            deck_id: 0,
            reserve,
            hand,
            staged_hand: None,
            waste: Vec::new(),
        }
    }

    /// Houses hold the Twos of clubs/diamonds/hearts/spades and four Kings;
    /// player 0 to move with the given reserve and a one-card hand.
    fn game_with_reserve(reserve: Vec<Card>) -> GameState {
        let mut houses: [Vec<Card>; 8] = Default::default();
        let fillers = [
            card(Suit::Clubs, Rank::Two),
            card(Suit::Diamonds, Rank::Two),
            card(Suit::Hearts, Rank::Two),
            card(Suit::Spades, Rank::Two),
            card(Suit::Clubs, Rank::King),
            card(Suit::Diamonds, Rank::King),
            card(Suit::Hearts, Rank::King),
            card(Suit::Spades, Rank::King),
        ];
        for (house, filler) in houses.iter_mut().zip(fillers) {
            house.push(filler);
        }
        GameState {
            config: RulesConfig::default(),
            status: GameStatus::InProgress,
            turn_player: 0,
            players: [
                player(reserve, vec![card(Suit::Hearts, Rank::Nine)]),
                player(Vec::new(), vec![card(Suit::Spades, Rank::Nine)]),
            ],
            houses,
            foundations: std::array::from_fn(|_| Foundation {
                suit: None,
                cards: Vec::new(),
            }),
            last_event: None,
            turn_deadline_ms: None,
            winner: None,
        }
    }

    #[test]
    fn auto_move_plays_reserve_to_foundation_first() {
        let ace = card(Suit::Hearts, Rank::Ace);
        let state = game_with_reserve(vec![ace]);
        let chosen = pick_auto_move(&state, 0).unwrap();
        assert_eq!(
            chosen,
            Move::Play {
                card: ace,
                target: ZoneTarget::Foundation { index: 0 }
            }
        );
    }

    #[test]
    fn auto_move_prefers_reserve_over_house_shuffles() {
        let queen = card(Suit::Hearts, Rank::Queen);
        let state = game_with_reserve(vec![queen]);
        let chosen = pick_auto_move(&state, 0).unwrap();
        assert!(matches!(chosen, Move::Play { card, .. } if card == queen));
    }

    #[test]
    fn auto_move_draws_when_nothing_can_be_played() {
        let state = game_with_reserve(Vec::new());
        assert_eq!(pick_auto_move(&state, 0), Some(Move::DrawFromHand));
    }

    #[test]
    fn auto_move_returns_none_when_it_is_not_the_players_turn() {
        let state = game_with_reserve(Vec::new());
        assert_eq!(pick_auto_move(&state, 1), None);
    }

    #[test]
    fn meaningful_move_skips_house_to_house_plays() {
        let mut state = game_with_reserve(Vec::new());
        // Queen of spades on a red King is a legal but pointless shuffle candidate.
        state.houses[0] = vec![
            card(Suit::Clubs, Rank::Five),
            card(Suit::Spades, Rank::Queen),
        ];
        let legal = state.legal_moves(0);
        assert!(legal.iter().any(is_house));
        assert_eq!(
            pick_meaningful_move(&legal, &state, 0),
            Some(Move::DrawFromHand)
        );
    }

    #[tokio::test]
    async fn ai_move_without_service_uses_heuristic_and_prefers_foundation() {
        let ace = card(Suit::Hearts, Rank::Ace);
        let state = game_with_reserve(vec![card(Suit::Clubs, Rank::Queen), ace]);
        let chosen = pick_ai_move(&state, 0, "hard", None).await.unwrap();
        assert!(is_foundation(&chosen));
    }

    #[tokio::test]
    async fn ai_move_falls_back_when_service_is_unreachable() {
        let state = game_with_reserve(Vec::new());
        // Nothing can listen on port 0, so the connection fails immediately.
        let chosen = pick_ai_move(&state, 0, "easy", Some("http://127.0.0.1:0")).await;
        assert_eq!(chosen, Some(Move::DrawFromHand));
    }
}
