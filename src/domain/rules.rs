//! Tonj (Russian Bank / Crapette) - two-player card game, two decks, 104 cards.
//! Rules: houses (descending, alternating colors), foundations (A→K by suit),
//! reserve (13, top visible), hand, waste. Tonj = opponent interrupt.

use rand::seq::SliceRandom;
use rand::thread_rng;
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};
use thiserror::Error;

/// Turn duration in seconds.
pub const TURN_TIME_SECS: u64 = 20;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum Suit {
    Clubs,
    Diamonds,
    Hearts,
    Spades,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Rank {
    Ace = 1,
    Two,
    Three,
    Four,
    Five,
    Six,
    Seven,
    Eight,
    Nine,
    Ten,
    Jack,
    Queen,
    King,
}

impl Rank {
    /// For first-player: King=14 high, Ace=1 low (lower rank starts)
    pub fn rank_for_first_player(self) -> u8 {
        match self {
            Rank::Ace => 1,
            r => r as u8 + 1,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum Color {
    Red,
    Black,
}

impl Suit {
    pub fn color(self) -> Color {
        match self {
            Suit::Clubs | Suit::Spades => Color::Black,
            Suit::Diamonds | Suit::Hearts => Color::Red,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub struct Card {
    pub suit: Suit,
    pub rank: Rank,
    pub deck_id: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RulesConfig {
    pub reserve_size: usize,
}

impl Default for RulesConfig {
    fn default() -> Self {
        Self { reserve_size: 13 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum GameStatus {
    WaitingForPlayers,
    InProgress,
    Finished,
}

/// Per player: reserve (13), hand/stock (35), waste
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerState {
    pub id: String,
    pub deck_id: u8,
    /// Reserve: 12 face-down + 1 face-up. Last is visible.
    pub reserve: Vec<Card>,
    /// Hand/stock: face down. Top = last element.
    pub hand: Vec<Card>,
    /// Staged: hand card we've turned up this turn (available to play).
    pub staged_hand: Option<Card>,
    /// Waste: cards discarded when unplayable.
    pub waste: Vec<Card>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Foundation {
    pub suit: Option<Suit>,
    pub cards: Vec<Card>,
}

/// 8 shared houses (tableau). Index 0-3 from player 0's deal, 4-7 from player 1.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameState {
    pub config: RulesConfig,
    pub status: GameStatus,
    pub turn_player: usize,
    pub players: [PlayerState; 2],
    /// 8 shared houses (tableau). Both players play on any.
    pub houses: [Vec<Card>; 8],
    /// 8 foundations (Ace→King by suit). Center.
    pub foundations: [Foundation; 8],
    pub last_event: Option<GameEvent>,
    /// Unix timestamp (ms) when the current turn expires. `None` if game not in progress.
    pub turn_deadline_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum ZoneTarget {
    House { index: usize },
    Foundation { index: usize },
    OpponentReserve { player: usize },
    OpponentWaste { player: usize },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum Move {
    /// Flip waste pile into hand (when hand empty). Does not draw/reveal the top card.
    FlipWasteIntoHand,
    /// Draw (reveal) the top card from hand to staged. Hand must have cards.
    DrawFromHand,
    Play { card: Card, target: ZoneTarget },
    DiscardToWaste { card: Card },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum GameEvent {
    CardPlayed { player: usize, card: Card, target: ZoneTarget },
    Discarded { player: usize, card: Card },
    /// Waste flipped into hand (no card drawn)
    FlipWasteIntoHand { player: usize },
    /// Player drew a card from hand (staged for play or discard)
    DrawFromHand { player: usize },
    /// Auto-Tonj: player missed a mandatory foundation play, turn stolen.
    Tonj { player: usize },
    TurnPassed { next_player: usize },
    GameEnd { winner: usize },
}

#[derive(Debug, Clone, Copy)]
enum CardSource {
    House(usize),
    Reserve,
    StagedHand,
}

#[derive(Debug, Error)]
pub enum RulesError {
    #[error("illegal move")]
    IllegalMove,
    #[error("card not available")]
    CardNotAvailable,
    #[error("game already finished")]
    GameFinished,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn deadline_from_now() -> Option<u64> {
    Some(now_ms() + TURN_TIME_SECS * 1000)
}

impl GameState {
    /// Reset the turn deadline to TURN_TIME_SECS from now.
    pub fn reset_deadline(&mut self) {
        self.turn_deadline_ms = deadline_from_now();
    }

    pub fn new(player_a: &str, player_b: &str, config: RulesConfig) -> Self {
        let mut deck_a = standard_deck(0);
        let mut deck_b = standard_deck(1);
        deck_a.shuffle(&mut thread_rng());
        deck_b.shuffle(&mut thread_rng());

        let (reserve_a, houses_a, hand_a) = deal_player(&mut deck_a, config.reserve_size, 0);
        let (reserve_b, houses_b, hand_b) = deal_player(&mut deck_b, config.reserve_size, 1);

        let mut houses: [Vec<Card>; 8] = Default::default();
        for (i, h) in houses_a.into_iter().enumerate() {
            houses[i] = vec![h];
        }
        for (i, h) in houses_b.into_iter().enumerate() {
            houses[4 + i] = vec![h];
        }

        let first = who_starts(&reserve_a, &reserve_b);

        Self {
            config,
            status: GameStatus::InProgress,
            turn_player: first,
            players: [
                PlayerState {
                    id: player_a.to_string(),
                    deck_id: 0,
                    reserve: reserve_a,
                    hand: hand_a,
                    staged_hand: None,
                    waste: Vec::new(),
                },
                PlayerState {
                    id: player_b.to_string(),
                    deck_id: 1,
                    reserve: reserve_b,
                    hand: hand_b,
                    staged_hand: None,
                    waste: Vec::new(),
                },
            ],
            houses,
            foundations: std::array::from_fn(|_| Foundation {
                suit: None,
                cards: Vec::new(),
            }),
            last_event: None,
            turn_deadline_ms: deadline_from_now(),
        }
    }

    pub fn legal_moves(&self, player: usize) -> Vec<Move> {
        if self.status != GameStatus::InProgress || player != self.turn_player {
            return Vec::new();
        }
        self.legal_moves_inner(player)
    }

    fn legal_moves_inner(&self, player: usize) -> Vec<Move> {
        let mut moves = Vec::new();
        let me = &self.players[player];
        let available = self.available_cards(player);
        for card in available {
            for i in 0..8 {
                if self.can_play_to_foundation(*card, i) {
                    moves.push(Move::Play {
                        card: *card,
                        target: ZoneTarget::Foundation { index: i },
                    });
                }
            }
            for i in 0..8 {
                if self.can_play_to_house(*card, i) {
                    moves.push(Move::Play {
                        card: *card,
                        target: ZoneTarget::House { index: i },
                    });
                }
            }
            let opp = 1 - player;
            if self.can_load_opponent_reserve(*card, opp) {
                moves.push(Move::Play {
                    card: *card,
                    target: ZoneTarget::OpponentReserve { player: opp },
                });
            }
            if self.can_load_opponent_waste(*card, opp) {
                moves.push(Move::Play {
                    card: *card,
                    target: ZoneTarget::OpponentWaste { player: opp },
                });
            }
        }
        if self.must_discard(player) {
            if let Some(card) = me.staged_hand {
                moves.push(Move::DiscardToWaste { card });
            }
        }
        if self.can_flip_waste(player) && !self.must_discard(player) {
            moves.push(Move::FlipWasteIntoHand);
        }
        if self.can_draw_from_hand(player) && !self.must_discard(player) {
            moves.push(Move::DrawFromHand);
        }
        moves
    }

    fn available_cards(&self, player: usize) -> Vec<&Card> {
        let me = &self.players[player];
        // If a card was drawn from the hand, only that card can be played.
        if let Some(ref c) = me.staged_hand {
            return vec![c];
        }
        let mut cards = Vec::new();
        for house in &self.houses {
            if let Some(top) = house.last() {
                cards.push(top);
            }
        }
        if let Some(top) = me.reserve.last() {
            cards.push(top);
        }
        cards
    }

    /// Flip waste into hand: hand empty, waste non-empty. Reserve blocks if it has a play.
    fn can_flip_waste(&self, player: usize) -> bool {
        let me = &self.players[player];
        if me.staged_hand.is_some() {
            return false;
        }
        if !me.hand.is_empty() || me.waste.is_empty() {
            return false;
        }
        if let Some(&reserve_top) = me.reserve.last() {
            if self.card_has_any_play(reserve_top, player) {
                return false;
            }
        }
        true
    }

    /// Draw from hand: hand has cards (flip must have happened first if hand was empty).
    fn can_draw_from_hand(&self, player: usize) -> bool {
        let me = &self.players[player];
        if me.staged_hand.is_some() {
            return false;
        }
        if let Some(&reserve_top) = me.reserve.last() {
            if self.card_has_any_play(reserve_top, player) {
                return false;
            }
        }
        !me.hand.is_empty()
    }

    fn card_has_any_play(&self, card: Card, player: usize) -> bool {
        for i in 0..8 {
            if self.can_play_to_foundation(card, i) || self.can_play_to_house(card, i) {
                return true;
            }
        }
        let opp = 1 - player;
        self.can_load_opponent_reserve(card, opp) || self.can_load_opponent_waste(card, opp)
    }

    /// Staged hand must be discarded when it has no valid play anywhere.
    /// Uses card_has_any_play directly to avoid infinite recursion with legal_moves_inner.
    fn must_discard(&self, player: usize) -> bool {
        let me = &self.players[player];
        let Some(staged) = me.staged_hand else {
            return false;
        };
        !self.card_has_any_play(staged, player)
    }

    fn can_play_to_foundation(&self, card: Card, index: usize) -> bool {
        let f = &self.foundations[index];
        if f.cards.is_empty() {
            return card.rank == Rank::Ace;
        }
        let top = f.cards.last().unwrap();
        top.suit == card.suit && (top.rank as u8).saturating_add(1) == card.rank as u8
    }

    fn can_play_to_house(&self, card: Card, index: usize) -> bool {
        let house = &self.houses[index];
        if house.is_empty() {
            return true;
        }
        let top = house.last().unwrap();
        top.suit.color() != card.suit.color() && top.rank as u8 == (card.rank as u8).saturating_add(1)
    }

    fn can_load_opponent_reserve(&self, card: Card, opp: usize) -> bool {
        let opp_reserve = &self.players[opp].reserve;
        let Some(top) = opp_reserve.last() else {
            return false;
        };
        top.suit == card.suit && rank_adjacent(top.rank, card.rank)
    }

    fn can_load_opponent_waste(&self, card: Card, opp: usize) -> bool {
        let opp_waste = &self.players[opp].waste;
        let Some(top) = opp_waste.last() else {
            return false;
        };
        top.suit == card.suit && rank_adjacent(top.rank, card.rank)
    }

    /// Check if the current player has any foundation play available right now.
    pub fn has_foundation_play(&self, player: usize) -> bool {
        let available = self.available_cards(player);
        for card in &available {
            for i in 0..8 {
                if self.can_play_to_foundation(**card, i) {
                    return true;
                }
            }
        }
        false
    }

    pub fn apply_move(&mut self, player: usize, mv: Move) -> Result<(), RulesError> {
        if self.status != GameStatus::InProgress {
            return Err(RulesError::GameFinished);
        }
        if player != self.turn_player {
            return Err(RulesError::IllegalMove);
        }
        let result = match mv {
            Move::FlipWasteIntoHand => {
                if self.players[player].staged_hand.is_some() {
                    return Err(RulesError::IllegalMove);
                }
                let me = &mut self.players[player];
                if !me.hand.is_empty() || me.waste.is_empty() {
                    return Err(RulesError::IllegalMove);
                }
                std::mem::swap(&mut me.hand, &mut me.waste);
                me.hand.reverse();
                self.last_event = Some(GameEvent::FlipWasteIntoHand { player });
                Ok(())
            }
            Move::DrawFromHand => {
                if self.players[player].staged_hand.is_some() {
                    return Err(RulesError::IllegalMove);
                }
                let triggers_tonj = self.has_foundation_play(player);
                let me = &mut self.players[player];
                if me.hand.is_empty() {
                    return Err(RulesError::IllegalMove);
                }
                let card = me.hand.pop().unwrap();
                me.staged_hand = Some(card);
                if triggers_tonj {
                    self.turn_player = 1 - player;
                    self.maybe_flip_waste_into_hand(self.turn_player);
                    self.last_event = Some(GameEvent::Tonj { player: 1 - player });
                } else {
                    self.last_event = Some(GameEvent::DrawFromHand { player });
                }
                Ok(())
            }
            Move::Play { card, target } => {
                let is_foundation = matches!(target, ZoneTarget::Foundation { .. });
                // Tonj only when the card we're playing could have gone to foundation (we played it elsewhere).
                // Don't tonj for "other" foundation plays—e.g. playing reserve top reveals a fit underneath;
                // the revealed card wasn't visible/playable when we made our move.
                let card_could_go_to_foundation = (0..8).any(|i| self.can_play_to_foundation(card, i));
                let triggers_tonj = !is_foundation && card_could_go_to_foundation;
                self.play_card(player, card, target.clone())?;
                self.last_event = Some(GameEvent::CardPlayed {
                    player,
                    card,
                    target,
                });
                self.check_win();
                if triggers_tonj {
                    self.turn_player = 1 - player;
                    self.maybe_flip_waste_into_hand(self.turn_player);
                    self.last_event = Some(GameEvent::Tonj { player: 1 - player });
                } else {
                    self.maybe_end_turn(player);
                }
                Ok(())
            }
            Move::DiscardToWaste { card } => {
                let triggers_tonj = self.has_foundation_play(player);
                let me = &mut self.players[player];
                if me.staged_hand != Some(card) {
                    return Err(RulesError::CardNotAvailable);
                }
                me.staged_hand = None;
                me.waste.push(card);
                self.last_event = Some(GameEvent::Discarded { player, card });
                if triggers_tonj {
                    self.turn_player = 1 - player;
                    self.maybe_flip_waste_into_hand(self.turn_player);
                    self.last_event = Some(GameEvent::Tonj { player: 1 - player });
                } else {
                    self.end_turn();
                }
                Ok(())
            }
        };
        if result.is_ok() {
            self.reset_deadline();
            if self.status == GameStatus::Finished {
                self.turn_deadline_ms = None;
            }
        }
        result
    }

    fn play_card(
        &mut self,
        player: usize,
        card: Card,
        target: ZoneTarget,
    ) -> Result<(), RulesError> {
        let source = self.take_available_card(player, card)?;
        match target {
            ZoneTarget::Foundation { index } => {
                if !self.can_play_to_foundation(card, index) {
                    self.put_card_back(player, card, source);
                    return Err(RulesError::IllegalMove);
                }
                let f = &mut self.foundations[index];
                if f.cards.is_empty() {
                    f.suit = Some(card.suit);
                }
                f.cards.push(card);
            }
            ZoneTarget::House { index } => {
                if !self.can_play_to_house(card, index) {
                    self.put_card_back(player, card, source);
                    return Err(RulesError::IllegalMove);
                }
                self.houses[index].push(card);
            }
            ZoneTarget::OpponentReserve { player: opp } => {
                if !self.can_load_opponent_reserve(card, opp) {
                    self.put_card_back(player, card, source);
                    return Err(RulesError::IllegalMove);
                }
                self.players[opp].reserve.push(card);
            }
            ZoneTarget::OpponentWaste { player: opp } => {
                if !self.can_load_opponent_waste(card, opp) {
                    self.put_card_back(player, card, source);
                    return Err(RulesError::IllegalMove);
                }
                self.players[opp].waste.push(card);
            }
        }
        self.reveal_next_reserve(player, source);
        Ok(())
    }

    fn take_available_card(&mut self, player: usize, card: Card) -> Result<CardSource, RulesError> {
        for (i, house) in self.houses.iter_mut().enumerate() {
            if house.last() == Some(&card) {
                house.pop();
                return Ok(CardSource::House(i));
            }
        }
        let me = &mut self.players[player];
        if me.reserve.last() == Some(&card) {
            me.reserve.pop();
            return Ok(CardSource::Reserve);
        }
        if me.staged_hand == Some(card) {
            me.staged_hand = None;
            return Ok(CardSource::StagedHand);
        }
        Err(RulesError::CardNotAvailable)
    }

    fn put_card_back(&mut self, player: usize, card: Card, source: CardSource) {
        match source {
            CardSource::House(i) => self.houses[i].push(card),
            CardSource::Reserve => self.players[player].reserve.push(card),
            CardSource::StagedHand => self.players[player].staged_hand = Some(card),
        }
    }

    fn reveal_next_reserve(&mut self, _player: usize, _source: CardSource) {
        // Reserve: when we play from it, next card is already visible (we just pop)
    }

    fn check_win(&mut self) {
        for (i, p) in self.players.iter().enumerate() {
            if p.hand.is_empty()
                && p.reserve.is_empty()
                && p.waste.is_empty()
                && p.staged_hand.is_none()
            {
                self.status = GameStatus::Finished;
                self.last_event = Some(GameEvent::GameEnd { winner: i });
            }
        }
    }

    /// Turn ends only on DiscardToWaste or Tonj — not automatically when hand is empty.
    /// This is a no-op; we no longer auto-end when the player has no moves.
    fn maybe_end_turn(&mut self, _player: usize) {
        // Intentionally no-op: turn ends only when player discards to waste or gets Tonj'd.
    }

    fn end_turn(&mut self) {
        self.turn_player = 1 - self.turn_player;
        self.maybe_flip_waste_into_hand(self.turn_player);
        // Don't overwrite Discarded or Tonj — those are the primary turn-ending events for UX
        let preserve = matches!(
            self.last_event,
            Some(GameEvent::Discarded { .. } | GameEvent::Tonj { .. })
        );
        if !preserve {
            self.last_event = Some(GameEvent::TurnPassed {
                next_player: self.turn_player,
            });
        }
    }

    /// Force end the current turn (e.g. to break infinite house-to-house loops).
    pub fn force_end_turn(&mut self) {
        self.end_turn();
    }

    /// Fingerprint for loop detection: houses and foundations (the parts that can cycle).
    pub fn loop_fingerprint(&self) -> String {
        let mut s = String::new();
        for house in &self.houses {
            if let Some(c) = house.last() {
                s.push_str(&format!("{:?}", (c.suit, c.rank, c.deck_id)));
            } else {
                s.push('E');
            }
        }
        for f in &self.foundations {
            if let Some(c) = f.cards.last() {
                s.push_str(&format!("{:?}", (c.suit, c.rank)));
            } else {
                s.push('E');
            }
        }
        s
    }

    /// When the turn starts: if hand is empty and waste has cards, flip waste into hand (reversed).
    fn maybe_flip_waste_into_hand(&mut self, player: usize) {
        let me = &mut self.players[player];
        if me.hand.is_empty() && !me.waste.is_empty() && me.staged_hand.is_none() {
            std::mem::swap(&mut me.hand, &mut me.waste);
            me.hand.reverse();
        }
    }
}

fn rank_adjacent(a: Rank, b: Rank) -> bool {
    (a as u8).abs_diff(b as u8) == 1
}

/// Deal: reserve (13), houses (4), hand (35)
fn deal_player(
    deck: &mut Vec<Card>,
    reserve_size: usize,
    deck_id: u8,
) -> (Vec<Card>, [Card; 4], Vec<Card>) {
    let reserve: Vec<Card> = deck.drain(0..reserve_size).collect();
    let houses_arr: Vec<Card> = deck.drain(0..4).collect();
    let mut houses = [Card {
        suit: Suit::Clubs,
        rank: Rank::Ace,
        deck_id,
    }; 4];
    for (i, c) in houses_arr.into_iter().enumerate() {
        houses[i] = c;
    }
    let hand: Vec<Card> = deck.drain(..).collect();
    (reserve, houses, hand)
}

fn who_starts(reserve_a: &[Card], reserve_b: &[Card]) -> usize {
    let top_a = reserve_a.last().map(|c| c.rank.rank_for_first_player()).unwrap_or(0);
    let top_b = reserve_b.last().map(|c| c.rank.rank_for_first_player()).unwrap_or(0);
    if top_a <= top_b {
        0
    } else {
        1
    }
}

fn standard_deck(deck_id: u8) -> Vec<Card> {
    let mut cards = Vec::with_capacity(52);
    for suit in [Suit::Clubs, Suit::Diamonds, Suit::Hearts, Suit::Spades] {
        for rank in [
            Rank::Ace, Rank::Two, Rank::Three, Rank::Four, Rank::Five, Rank::Six,
            Rank::Seven, Rank::Eight, Rank::Nine, Rank::Ten, Rank::Jack, Rank::Queen, Rank::King,
        ] {
            cards.push(Card { suit, rank, deck_id });
        }
    }
    cards
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn foundation_builds_ascending() {
        let mut game = GameState::new("a", "b", RulesConfig::default());
        let ace = Card {
            suit: Suit::Clubs,
            rank: Rank::Ace,
            deck_id: 0,
        };
        let two = Card {
            suit: Suit::Clubs,
            rank: Rank::Two,
            deck_id: 0,
        };
        game.players[0].reserve = vec![two, ace];
        game.apply_move(
            0,
            Move::Play {
                card: ace,
                target: ZoneTarget::Foundation { index: 0 },
            },
        )
        .unwrap();
        game.apply_move(
            0,
            Move::Play {
                card: two,
                target: ZoneTarget::Foundation { index: 0 },
            },
        )
        .unwrap();
        assert_eq!(game.foundations[0].cards.len(), 2);
    }
}
