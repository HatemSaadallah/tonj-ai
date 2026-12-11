use super::*;
use crate::domain::viewer::SeatRatings;
use rand::rngs::StdRng;
use rand::SeedableRng;
use std::collections::HashSet;

const TOTAL_CARDS: usize = 104;
const ALICE: &str = "6f1c0d7e-1b7a-4c55-9d1e-alice";
const BOB: &str = "0a9b8c7d-6e5f-4a3b-8c2d-bob";

fn card(suit: Suit, rank: Rank, deck_id: u8) -> Card {
    Card {
        suit,
        rank,
        deck_id,
    }
}

fn play(card: Card, target: ZoneTarget) -> Move {
    Move::Play { card, target }
}

/// In-progress game with every pile empty and player 0 to move.
fn bare_game() -> GameState {
    let empty_player = |id: &str, deck_id: u8| new_player(id, deck_id, Vec::new(), Vec::new());
    GameState {
        config: RulesConfig::default(),
        status: GameStatus::InProgress,
        turn_player: 0,
        players: [empty_player(ALICE, 0), empty_player(BOB, 1)],
        houses: Default::default(),
        foundations: std::array::from_fn(|_| Foundation {
            suit: None,
            cards: Vec::new(),
        }),
        last_event: None,
        turn_deadline_ms: Some(now_ms() + 1_000),
        winner: None,
    }
}

/// Bare game whose houses hold the eight Twos. With empty foundations a Two
/// fits nowhere and accepts only an Ace, so these houses offer no plays on
/// their own. Player 1 holds one hand card so nobody "wins" by having nothing.
fn blocked_game() -> GameState {
    let mut game = bare_game();
    let suits = [Suit::Clubs, Suit::Diamonds, Suit::Hearts, Suit::Spades];
    for (i, house) in game.houses.iter_mut().enumerate() {
        let deck_id = u8::from(i >= 4);
        *house = vec![card(suits[i % 4], Rank::Two, deck_id)];
    }
    game.players[1].hand = vec![card(Suit::Clubs, Rank::Seven, 1)];
    game
}

fn all_cards(game: &GameState) -> Vec<Card> {
    let mut cards = Vec::new();
    for p in &game.players {
        cards.extend(&p.reserve);
        cards.extend(&p.hand);
        cards.extend(&p.waste);
        cards.extend(p.staged_hand);
    }
    for house in &game.houses {
        cards.extend(house);
    }
    for foundation in &game.foundations {
        cards.extend(&foundation.cards);
    }
    cards
}

/// No card lost or duplicated: exactly `expected` cards, all distinct.
fn assert_card_set(game: &GameState, expected: usize) {
    let cards = all_cards(game);
    let unique: HashSet<Card> = cards.iter().copied().collect();
    assert_eq!(cards.len(), expected, "card count changed");
    assert_eq!(unique.len(), expected, "duplicate card appeared");
}

fn assert_all_cards_conserved(game: &GameState) {
    assert_card_set(game, TOTAL_CARDS);
}

/// Play seeded random games, calling `inspect` before every move.
fn simulate_games(
    seeds: std::ops::Range<u64>,
    max_moves: usize,
    mut inspect: impl FnMut(&GameState),
) {
    for seed in seeds {
        let mut rng = StdRng::seed_from_u64(seed);
        let mut game = GameState::new_with_rng(ALICE, BOB, RulesConfig::default(), &mut rng);
        for _ in 0..max_moves {
            if game.status == GameStatus::Finished {
                break;
            }
            inspect(&game);
            let player = game.turn_player;
            let moves = game.legal_moves(player);
            if moves.is_empty() {
                game.force_end_turn();
                continue;
            }
            let chosen = moves[rng.gen_range(0..moves.len())].clone();
            game.apply_move(player, chosen.clone())
                .unwrap_or_else(|e| panic!("seed {seed}: legal move {chosen:?} failed: {e}"));
            assert_all_cards_conserved(&game);
        }
    }
}

#[test]
fn fresh_deal_has_all_104_unique_cards() {
    let game = GameState::new(ALICE, BOB, RulesConfig::default());
    assert_all_cards_conserved(&game);
    assert_eq!(game.players[0].reserve.len(), 13);
    assert_eq!(game.players[0].hand.len(), 35);
    assert!(game.houses.iter().all(|h| h.len() == 1));
}

#[test]
fn seeded_deals_are_reproducible() {
    let deal = |seed| {
        let mut rng = StdRng::seed_from_u64(seed);
        GameState::new_with_rng(ALICE, BOB, RulesConfig::default(), &mut rng)
    };
    let (first, second) = (deal(7), deal(7));
    assert_eq!(first.players, second.players);
    assert_eq!(first.houses, second.houses);
}

#[test]
fn random_games_conserve_all_cards_after_every_move() {
    simulate_games(0..12, 1_500, assert_all_cards_conserved);
}

#[test]
fn every_legal_move_is_accepted_by_apply_move() {
    simulate_games(100..106, 600, |game| {
        let player = game.turn_player;
        for mv in game.legal_moves(player) {
            let mut trial = game.clone();
            let applied = trial.apply_move(player, mv.clone());
            assert_eq!(applied, Ok(()), "legal move {mv:?} rejected");
            assert_all_cards_conserved(&trial);
        }
    });
}

#[test]
fn foundation_builds_ascending() {
    let mut game = blocked_game();
    let ace = card(Suit::Clubs, Rank::Ace, 0);
    let three = card(Suit::Clubs, Rank::Three, 0);
    game.players[0].reserve = vec![three, ace];
    game.players[0].hand = vec![card(Suit::Hearts, Rank::King, 0)];

    game.apply_move(0, play(ace, ZoneTarget::Foundation { index: 0 }))
        .unwrap();
    let two_of_clubs = game.houses[0][0];
    game.apply_move(0, play(two_of_clubs, ZoneTarget::Foundation { index: 0 }))
        .unwrap();
    game.apply_move(0, play(three, ZoneTarget::Foundation { index: 0 }))
        .unwrap();

    assert_eq!(game.foundations[0].cards, vec![ace, two_of_clubs, three]);
    assert_eq!(game.foundations[0].suit, Some(Suit::Clubs));
}

#[test]
fn out_of_range_and_own_seat_targets_are_rejected_without_mutation() {
    let mut game = blocked_game();
    let five = card(Suit::Hearts, Rank::Five, 0);
    game.houses[0] = vec![five];
    // Player 0's own reserve and waste would accept the five if seats weren't checked.
    game.players[0].reserve = vec![card(Suit::Hearts, Rank::Six, 0)];
    game.players[0].waste = vec![card(Suit::Hearts, Rank::Four, 0)];
    let before = game.clone();

    let bad_targets = [
        ZoneTarget::House { index: 8 },
        ZoneTarget::House { index: usize::MAX },
        ZoneTarget::Foundation { index: 8 },
        ZoneTarget::Foundation { index: 999 },
        ZoneTarget::OpponentReserve { player: 2 },
        ZoneTarget::OpponentWaste { player: usize::MAX },
        ZoneTarget::OpponentReserve { player: 0 },
        ZoneTarget::OpponentWaste { player: 0 },
    ];
    for target in bad_targets {
        let result = game.apply_move(0, play(five, target.clone()));
        assert_eq!(result, Err(RulesError::IllegalMove), "target {target:?}");
        assert_eq!(game, before, "state mutated by {target:?}");
    }
}

#[test]
fn out_of_range_seats_never_panic() {
    let mut game = blocked_game();
    let before = game.clone();
    assert!(game.legal_moves(2).is_empty());
    assert!(!game.has_foundation_play(5));
    assert_eq!(game.first_foundation_playable_card(usize::MAX), None);
    assert_eq!(
        game.apply_move(2, Move::DrawFromHand),
        Err(RulesError::IllegalMove)
    );
    assert_eq!(game.resign(2), Err(RulesError::IllegalMove));
    assert_eq!(game, before);
}

#[test]
fn legal_moves_never_target_own_piles() {
    simulate_games(200..204, 400, |game| {
        let player = game.turn_player;
        for mv in game.legal_moves(player) {
            if let Move::Play {
                target:
                    ZoneTarget::OpponentReserve { player: p } | ZoneTarget::OpponentWaste { player: p },
                ..
            } = mv
            {
                assert_eq!(p, 1 - player);
            }
        }
    });
}

#[test]
fn staged_card_is_the_only_playable_card() {
    let mut game = blocked_game();
    let ace = card(Suit::Hearts, Rank::Ace, 0);
    let staged = card(Suit::Spades, Rank::King, 0);
    game.houses[0] = vec![ace];
    game.houses[1].clear();
    game.players[0].reserve = vec![card(Suit::Diamonds, Rank::Ace, 0)];
    game.players[0].staged_hand = Some(staged);
    let before = game.clone();

    for blocked in [ace, game.players[0].reserve[0]] {
        let result = game.apply_move(0, play(blocked, ZoneTarget::Foundation { index: 0 }));
        assert_eq!(result, Err(RulesError::CardNotAvailable));
        assert_eq!(game, before);
    }
    let moves = game.legal_moves(0);
    assert!(!moves.is_empty());
    assert!(moves.iter().all(
        |m| matches!(m, Move::Play { card, .. } | Move::DiscardToWaste { card } if *card == staged)
    ));
}

#[test]
fn reserve_with_a_play_blocks_drawing() {
    let mut game = blocked_game();
    game.players[0].reserve = vec![card(Suit::Spades, Rank::Ace, 0)];
    game.players[0].hand = vec![card(Suit::Hearts, Rank::King, 0)];
    let before = game.clone();

    assert!(!game.legal_moves(0).contains(&Move::DrawFromHand));
    assert_eq!(
        game.apply_move(0, Move::DrawFromHand),
        Err(RulesError::IllegalMove)
    );
    assert_eq!(game, before);
}

#[test]
fn reserve_with_a_play_blocks_flipping_waste() {
    let mut game = blocked_game();
    game.players[0].reserve = vec![card(Suit::Spades, Rank::Ace, 0)];
    game.players[0].waste = vec![card(Suit::Hearts, Rank::King, 0)];
    let before = game.clone();

    assert!(!game.legal_moves(0).contains(&Move::FlipWasteIntoHand));
    assert_eq!(
        game.apply_move(0, Move::FlipWasteIntoHand),
        Err(RulesError::IllegalMove)
    );
    assert_eq!(game, before);
}

#[test]
fn unplayable_reserve_allows_drawing_and_flipping() {
    let mut game = blocked_game();
    game.players[0].reserve = vec![card(Suit::Spades, Rank::King, 0)];
    game.players[0].waste = vec![card(Suit::Hearts, Rank::King, 0)];

    game.apply_move(0, Move::FlipWasteIntoHand).unwrap();
    assert_eq!(game.players[0].hand.len(), 1);
    game.apply_move(0, Move::DrawFromHand).unwrap();
    assert_eq!(
        game.players[0].staged_hand,
        Some(card(Suit::Hearts, Rank::King, 0))
    );
}

#[test]
fn discarding_a_foundation_playable_staged_card_dumps_it_and_triggers_tonj() {
    let mut game = blocked_game();
    let ace = card(Suit::Clubs, Rank::Ace, 0);
    game.players[0].staged_hand = Some(ace);

    assert!(game
        .legal_moves(0)
        .contains(&Move::DiscardToWaste { card: ace }));
    game.apply_move(0, Move::DiscardToWaste { card: ace })
        .unwrap();
    assert_eq!(game.players[0].staged_hand, None);
    assert_eq!(game.players[0].waste.last(), Some(&ace));
    assert_eq!(game.turn_player, 1);
    assert_eq!(
        game.last_event,
        Some(GameEvent::Tonj {
            player: 1,
            missed_card: Some(ace),
        })
    );
}

#[test]
fn discarding_a_house_playable_staged_card_ends_turn_without_tonj() {
    let mut game = blocked_game();
    let queen = card(Suit::Hearts, Rank::Queen, 0);
    game.houses[0] = vec![card(Suit::Spades, Rank::King, 0)];
    game.players[0].staged_hand = Some(queen);

    assert!(game
        .legal_moves(0)
        .contains(&Move::DiscardToWaste { card: queen }));
    game.apply_move(0, Move::DiscardToWaste { card: queen })
        .unwrap();
    assert_eq!(game.players[0].staged_hand, None);
    assert_eq!(game.players[0].waste.last(), Some(&queen));
    assert_eq!(game.turn_player, 1);
    assert_eq!(
        game.last_event,
        Some(GameEvent::Discarded {
            player: 0,
            card: queen,
        })
    );
}

#[test]
fn discard_requires_the_staged_card() {
    let mut game = blocked_game();
    game.players[0].staged_hand = Some(card(Suit::Spades, Rank::King, 0));
    let other = card(Suit::Hearts, Rank::King, 0);
    assert_eq!(
        game.apply_move(0, Move::DiscardToWaste { card: other }),
        Err(RulesError::CardNotAvailable)
    );
}

#[test]
fn discarding_an_unplayable_staged_card_ends_the_turn() {
    let mut game = blocked_game();
    let king = card(Suit::Spades, Rank::King, 0);
    game.players[0].staged_hand = Some(king);
    game.players[0].hand = vec![card(Suit::Hearts, Rank::Queen, 0)];

    game.apply_move(0, Move::DiscardToWaste { card: king })
        .unwrap();
    assert_eq!(game.players[0].waste, vec![king]);
    assert_eq!(game.players[0].staged_hand, None);
    assert_eq!(game.turn_player, 1);
    assert_eq!(
        game.last_event,
        Some(GameEvent::Discarded {
            player: 0,
            card: king
        })
    );
}

#[test]
fn playing_a_card_back_onto_its_own_house_is_rejected() {
    let mut game = blocked_game();
    let eight = card(Suit::Hearts, Rank::Eight, 0);
    game.houses[0] = vec![card(Suit::Spades, Rank::Nine, 0), eight];
    game.players[0].hand = vec![card(Suit::Hearts, Rank::King, 0)];
    let before = game.clone();

    let back_home = play(eight, ZoneTarget::House { index: 0 });
    assert!(!game.legal_moves(0).contains(&back_home));
    assert_eq!(game.apply_move(0, back_home), Err(RulesError::IllegalMove));
    assert_eq!(game, before);
}

#[test]
fn moving_a_lone_house_card_to_an_empty_house_is_rejected() {
    let mut game = blocked_game();
    let lone = card(Suit::Diamonds, Rank::Eight, 0);
    game.houses[1] = vec![lone];
    game.houses[2].clear();
    game.players[0].hand = vec![card(Suit::Hearts, Rank::King, 0)];
    let before = game.clone();

    let shuffle = play(lone, ZoneTarget::House { index: 2 });
    assert!(!game.legal_moves(0).contains(&shuffle));
    assert_eq!(game.apply_move(0, shuffle), Err(RulesError::IllegalMove));
    assert_eq!(game, before);
}

#[test]
fn moving_the_top_of_a_stacked_house_to_an_empty_house_is_allowed() {
    let mut game = blocked_game();
    let eight = card(Suit::Hearts, Rank::Eight, 0);
    game.houses[0] = vec![card(Suit::Spades, Rank::Nine, 0), eight];
    game.houses[2].clear();
    game.players[0].hand = vec![card(Suit::Hearts, Rank::King, 0)];

    let to_empty = play(eight, ZoneTarget::House { index: 2 });
    assert!(game.legal_moves(0).contains(&to_empty));
    game.apply_move(0, to_empty).unwrap();
    assert_eq!(game.houses[2], vec![eight]);
}

#[test]
fn winning_move_that_skips_a_foundation_still_ends_the_game() {
    let mut game = blocked_game();
    let ace = card(Suit::Hearts, Rank::Ace, 0);
    game.players[0].reserve = vec![ace];
    let onto_two_of_clubs = play(ace, ZoneTarget::House { index: 0 });

    game.apply_move(0, onto_two_of_clubs).unwrap();

    assert_eq!(game.status, GameStatus::Finished);
    assert_eq!(game.winner, Some(0));
    assert_eq!(game.last_event, Some(GameEvent::GameEnd { winner: 0 }));
    assert_eq!(
        game.turn_player, 0,
        "Tonj must not steal the turn after a win"
    );
    assert_eq!(game.turn_deadline_ms, None);
    assert_eq!(
        game.apply_move(0, Move::DrawFromHand),
        Err(RulesError::GameFinished)
    );
}

#[test]
fn skipping_a_foundation_play_with_a_card_triggers_tonj() {
    let mut game = blocked_game();
    let ace = card(Suit::Hearts, Rank::Ace, 0);
    game.players[0].reserve = vec![card(Suit::Spades, Rank::King, 0), ace];

    game.apply_move(0, play(ace, ZoneTarget::House { index: 0 }))
        .unwrap();

    assert_eq!(game.turn_player, 1);
    assert_eq!(
        game.last_event,
        Some(GameEvent::Tonj {
            player: 1,
            missed_card: Some(ace)
        })
    );
}

#[test]
fn tonj_on_draw_leaves_the_hand_untouched() {
    let mut game = blocked_game();
    let missed = card(Suit::Diamonds, Rank::Ace, 1);
    game.houses[3] = vec![missed];
    let hand = vec![
        card(Suit::Clubs, Rank::Five, 0),
        card(Suit::Clubs, Rank::Six, 0),
    ];
    game.players[0].hand = hand.clone();

    game.apply_move(0, Move::DrawFromHand).unwrap();

    assert_eq!(game.turn_player, 1);
    assert_eq!(game.players[0].staged_hand, None);
    assert_eq!(game.players[0].hand, hand);
    assert_eq!(
        game.last_event,
        Some(GameEvent::Tonj {
            player: 1,
            missed_card: Some(missed)
        })
    );
    // 8 house cards + 2 in player 0's hand + 1 in player 1's hand.
    assert_card_set(&game, 11);
}

#[test]
fn force_end_turn_passes_the_turn_with_a_fresh_deadline() {
    let mut game = blocked_game();
    game.turn_deadline_ms = Some(0);
    let before_call = now_ms();

    game.force_end_turn();

    assert_eq!(game.turn_player, 1);
    let deadline = game.turn_deadline_ms.expect("deadline set");
    assert!(
        deadline > before_call,
        "deadline {deadline} not in the future"
    );
}

#[test]
fn force_end_turn_does_nothing_once_finished() {
    let mut game = blocked_game();
    game.resign(0).unwrap();
    game.force_end_turn();
    assert_eq!(game.turn_player, 0);
    assert_eq!(game.turn_deadline_ms, None);
}

#[test]
fn player_left_without_moves_passes_the_turn_automatically() {
    let mut game = blocked_game();
    let queen = card(Suit::Hearts, Rank::Queen, 0);
    game.players[0].reserve = vec![card(Suit::Spades, Rank::King, 0), queen];
    game.players[1].waste = vec![card(Suit::Hearts, Rank::Jack, 1)];

    game.apply_move(0, play(queen, ZoneTarget::OpponentWaste { player: 1 }))
        .unwrap();

    assert_eq!(game.turn_player, 1);
    assert_eq!(
        game.last_event,
        Some(GameEvent::TurnPassed { next_player: 1 })
    );
    assert!(game.turn_deadline_ms.is_some());
}

#[test]
fn new_waiting_game_has_no_clock_and_no_second_player() {
    let game = GameState::new_waiting(ALICE, RulesConfig::default());
    assert_eq!(game.status, GameStatus::WaitingForPlayers);
    assert_eq!(game.turn_deadline_ms, None);
    assert!(game.players[1].id.is_empty());
    assert!(game.legal_moves(game.turn_player).is_empty());
    assert_all_cards_conserved(&game);
}

#[test]
fn starting_a_waiting_game_seats_player_two_and_starts_the_clock() {
    let mut game = GameState::new_waiting(ALICE, RulesConfig::default());
    game.start_waiting_game(BOB).unwrap();
    assert_eq!(game.status, GameStatus::InProgress);
    assert_eq!(game.players[1].id, BOB);
    assert!(game.turn_deadline_ms.is_some_and(|d| d > now_ms()));
    assert_eq!(
        game.start_waiting_game("carol"),
        Err(RulesError::NotWaitingForPlayers)
    );
}

#[test]
fn resigning_hands_the_win_to_the_opponent() {
    let mut game = blocked_game();
    game.turn_player = 1;
    game.resign(0).unwrap();
    assert_eq!(game.status, GameStatus::Finished);
    assert_eq!(game.winner, Some(1));
    assert_eq!(game.turn_deadline_ms, None);
    assert_eq!(
        game.last_event,
        Some(GameEvent::Resigned {
            player: 0,
            winner: 1
        })
    );
    assert_eq!(game.resign(1), Err(RulesError::GameFinished));
}

#[test]
fn resigning_a_waiting_game_is_rejected() {
    let mut game = GameState::new_waiting(ALICE, RulesConfig::default());
    assert_eq!(game.resign(0), Err(RulesError::IllegalMove));
}

#[test]
fn state_saved_before_winner_and_missed_card_still_loads() {
    let game = blocked_game();
    let mut json = serde_json::to_value(&game).unwrap();
    json.as_object_mut().unwrap().remove("winner");
    json["last_event"] = serde_json::json!({ "Tonj": { "player": 1 } });

    let loaded: GameState = serde_json::from_value(json).unwrap();
    assert_eq!(loaded.winner, None);
    assert_eq!(
        loaded.last_event,
        Some(GameEvent::Tonj {
            player: 1,
            missed_card: None
        })
    );
}

#[test]
fn viewer_state_hides_face_down_cards_and_user_ids() {
    let mut rng = StdRng::seed_from_u64(42);
    let game = GameState::new_with_rng(ALICE, BOB, RulesConfig::default(), &mut rng);

    let view = game.to_viewer(1, "pvp", "ABC123", None, SeatRatings::unrated());
    let json = serde_json::to_string(&view).unwrap();

    assert!(!json.contains(ALICE) && !json.contains(BOB));
    assert_eq!(view.players[0].name, "Player 1");
    assert_eq!(view.players[1].name, "Player 2");
    assert_eq!(view.viewer_index, 1);
    for player in &game.players {
        let (_, below_top) = player.reserve.split_last().unwrap();
        for hidden in below_top.iter().chain(&player.hand) {
            let hidden_json = serde_json::to_string(hidden).unwrap();
            assert!(!json.contains(&hidden_json), "leaked {hidden:?}");
        }
    }
    assert_eq!(
        view.players[0].reserve_top,
        game.players[0].reserve.last().copied()
    );
    assert_eq!(view.players[0].reserve_count, 13);
    assert_eq!(view.players[0].hand_count, 35);
}

#[test]
fn viewer_state_keeps_ai_names() {
    let game = GameState::new(ALICE, "AI Falcon", RulesConfig::default());
    let view = game.to_viewer(0, "pvai", "ABC123", Some("hard"), SeatRatings::unrated());
    assert_eq!(view.players[1].name, "AI Falcon");
    assert_eq!(view.players[0].name, "Player 1");
    assert_eq!(view.ai_profile.as_deref(), Some("hard"));
}

#[test]
fn flip_needs_an_empty_hand_and_a_waste_pile() {
    let mut game = blocked_game();
    game.players[0].hand = vec![card(Suit::Hearts, Rank::King, 0)];
    game.players[0].waste = vec![card(Suit::Hearts, Rank::Queen, 0)];
    assert_eq!(
        game.apply_move(0, Move::FlipWasteIntoHand),
        Err(RulesError::IllegalMove)
    );

    game.players[0].hand.clear();
    game.players[0].waste.clear();
    assert_eq!(
        game.apply_move(0, Move::FlipWasteIntoHand),
        Err(RulesError::IllegalMove)
    );
}

#[test]
fn draw_needs_cards_in_hand_and_no_staged_card() {
    let mut game = blocked_game();
    assert_eq!(
        game.apply_move(0, Move::DrawFromHand),
        Err(RulesError::IllegalMove)
    );

    game.players[0].hand = vec![card(Suit::Hearts, Rank::King, 0)];
    game.players[0].staged_hand = Some(card(Suit::Spades, Rank::King, 0));
    assert_eq!(
        game.apply_move(0, Move::DrawFromHand),
        Err(RulesError::IllegalMove)
    );
}

#[test]
fn revealing_a_foundation_card_under_the_reserve_is_not_tonj() {
    let mut game = blocked_game();
    let queen = card(Suit::Hearts, Rank::Queen, 0);
    let ace = card(Suit::Clubs, Rank::Ace, 0);
    game.players[0].reserve = vec![ace, queen];
    game.players[1].waste = vec![card(Suit::Hearts, Rank::Jack, 1)];

    game.apply_move(0, play(queen, ZoneTarget::OpponentWaste { player: 1 }))
        .unwrap();

    assert_eq!(
        game.turn_player, 0,
        "the newly visible ace is playable, not missed"
    );
    assert!(matches!(
        game.last_event,
        Some(GameEvent::CardPlayed { .. })
    ));
}

#[test]
fn viewer_state_hides_buried_waste_cards() {
    let mut game = blocked_game();
    let buried = card(Suit::Hearts, Rank::Five, 1);
    let top = card(Suit::Hearts, Rank::Six, 1);
    game.players[1].waste = vec![buried, top];
    let json =
        serde_json::to_string(&game.to_viewer(0, "pvp", "ABC123", None, SeatRatings::unrated()))
            .unwrap();
    assert!(!json.contains(&serde_json::to_string(&buried).unwrap()));
    assert!(json.contains(&serde_json::to_string(&top).unwrap()));
}

#[test]
fn viewer_state_shows_each_seats_rating_and_tier() {
    let game = GameState::new(ALICE, BOB, RulesConfig::default());
    let ratings = SeatRatings {
        elos: [1350, 980],
        deltas: None,
    };
    let view = game.to_viewer(0, "pvp", "ABC123", None, ratings);
    assert_eq!((view.players[0].elo, view.players[1].elo), (1350, 980));
    assert_eq!(view.players[0].rank_tier, "Tactician");
    assert_eq!(view.players[1].rank_tier, "Novice");
    assert_eq!((view.elo_delta, view.new_elo), (None, None));
}

#[test]
fn viewer_state_reports_only_the_viewers_own_rating_change() {
    let mut game = GameState::new(ALICE, BOB, RulesConfig::default());
    game.resign(0).unwrap();
    let ratings = SeatRatings {
        elos: [1188, 1212],
        deltas: Some([-12, 12]),
    };
    let loser = game.to_viewer(0, "pvp", "ABC123", None, ratings);
    let winner = game.to_viewer(1, "pvp", "ABC123", None, ratings);
    assert_eq!((loser.elo_delta, loser.new_elo), (Some(-12), Some(1188)));
    assert_eq!((winner.elo_delta, winner.new_elo), (Some(12), Some(1212)));
}
