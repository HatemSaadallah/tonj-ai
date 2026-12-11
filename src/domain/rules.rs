//! Tonj (Russian Bank / Crapette) - two-player card game, two decks, 104 cards.
//! Rules: houses (descending, alternating colors), foundations (A→K by suit),
//! reserve (13, top visible), hand, waste. Tonj = opponent interrupt.

use rand::seq::SliceRandom;
use rand::{thread_rng, Rng};
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};
use thiserror::Error;

pub use super::viewer::{display_name, ViewerGameState, ViewerPlayerState};

/// Turn duration in seconds.
pub const TURN_TIME_SECS: u64 = 20;

pub const HOUSE_COUNT: usize = 8;
pub const FOUNDATION_COUNT: usize = 8;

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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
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
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Foundation {
    pub suit: Option<Suit>,
    pub cards: Vec<Card>,
}

/// 8 shared houses (tableau). Index 0-3 from player 0's deal, 4-7 from player 1.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GameState {
    pub config: RulesConfig,
    pub status: GameStatus,
    pub turn_player: usize,
    pub players: [PlayerState; 2],
    /// 8 shared houses (tableau). Both players play on any.
    pub houses: [Vec<Card>; HOUSE_COUNT],
    /// 8 foundations (Ace→King by suit). Center.
    pub foundations: [Foundation; FOUNDATION_COUNT],
    pub last_event: Option<GameEvent>,
    /// Unix timestamp (ms) when the current turn expires. `None` if game not in progress.
    pub turn_deadline_ms: Option<u64>,
    /// Seat index of the winner once the game is finished.
    #[serde(default)]
    pub winner: Option<usize>,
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
    Play {
        card: Card,
        target: ZoneTarget,
    },
    DiscardToWaste {
        card: Card,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum GameEvent {
    CardPlayed {
        player: usize,
        card: Card,
        target: ZoneTarget,
    },
    Discarded {
        player: usize,
        card: Card,
    },
    /// Waste flipped into hand (no card drawn)
    FlipWasteIntoHand {
        player: usize,
    },
    /// Player drew a card from hand (staged for play or discard)
    DrawFromHand {
        player: usize,
    },
    /// Auto-Tonj: the other player missed a mandatory foundation play and
    /// `player` (who now has the turn) stole it.
    Tonj {
        player: usize,
        #[serde(default)]
        missed_card: Option<Card>,
    },
    TurnPassed {
        next_player: usize,
    },
    GameEnd {
        winner: usize,
    },
    Resigned {
        player: usize,
        winner: usize,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CardSource {
    House(usize),
    Reserve,
    StagedHand,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum RulesError {
    #[error("illegal move")]
    IllegalMove,
    #[error("card not available")]
    CardNotAvailable,
    #[error("game already finished")]
    GameFinished,
    #[error("game is not waiting for players")]
    NotWaitingForPlayers,
}

pub(crate) fn now_ms() -> u64 {
    let since_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    u64::try_from(since_epoch.as_millis()).unwrap_or(u64::MAX)
}

fn deadline_from_now() -> Option<u64> {
    Some(now_ms() + TURN_TIME_SECS * 1000)
}

/// The other seat, or `None` when `player` is not a valid seat.
fn opponent_of(player: usize) -> Option<usize> {
    match player {
        0 => Some(1),
        1 => Some(0),
        _ => None,
    }
}

impl GameState {
    /// Reset the turn deadline to TURN_TIME_SECS from now.
    pub fn reset_deadline(&mut self) {
        self.turn_deadline_ms = deadline_from_now();
    }

    pub fn new(player_a: &str, player_b: &str, config: RulesConfig) -> Self {
        Self::new_with_rng(player_a, player_b, config, &mut thread_rng())
    }

    /// Deal a game with a caller-supplied RNG (seeded RNGs give reproducible deals).
    pub fn new_with_rng<R: Rng + ?Sized>(
        player_a: &str,
        player_b: &str,
        config: RulesConfig,
        rng: &mut R,
    ) -> Self {
        let mut deck_a = standard_deck(0);
        let mut deck_b = standard_deck(1);
        deck_a.shuffle(rng);
        deck_b.shuffle(rng);

        let (reserve_a, houses_a, hand_a) = deal_player(&mut deck_a, config.reserve_size);
        let (reserve_b, houses_b, hand_b) = deal_player(&mut deck_b, config.reserve_size);

        let mut houses: [Vec<Card>; HOUSE_COUNT] = Default::default();
        for (i, card) in houses_a.into_iter().chain(houses_b).enumerate() {
            houses[i] = vec![card];
        }

        let first = who_starts(&reserve_a, &reserve_b);

        Self {
            config,
            status: GameStatus::InProgress,
            turn_player: first,
            players: [
                new_player(player_a, 0, reserve_a, hand_a),
                new_player(player_b, 1, reserve_b, hand_b),
            ],
            houses,
            foundations: std::array::from_fn(|_| Foundation {
                suit: None,
                cards: Vec::new(),
            }),
            last_event: None,
            turn_deadline_ms: deadline_from_now(),
            winner: None,
        }
    }

    /// A dealt game whose second seat is still empty. No turn timer runs until
    /// [`GameState::start_waiting_game`] fills the seat.
    pub fn new_waiting(player_a: &str, config: RulesConfig) -> Self {
        let mut game = Self::new(player_a, "", config);
        game.status = GameStatus::WaitingForPlayers;
        game.turn_deadline_ms = None;
        game
    }

    /// Seat the second player and start the clock.
    pub fn start_waiting_game(&mut self, player_b: &str) -> Result<(), RulesError> {
        if self.status != GameStatus::WaitingForPlayers {
            return Err(RulesError::NotWaitingForPlayers);
        }
        self.players[1].id = player_b.to_string();
        self.status = GameStatus::InProgress;
        self.reset_deadline();
        Ok(())
    }

    /// `player` concedes; the opponent wins immediately.
    pub fn resign(&mut self, player: usize) -> Result<(), RulesError> {
        let winner = opponent_of(player).ok_or(RulesError::IllegalMove)?;
        match self.status {
            GameStatus::InProgress => {}
            GameStatus::Finished => return Err(RulesError::GameFinished),
            GameStatus::WaitingForPlayers => return Err(RulesError::IllegalMove),
        }
        self.winner = Some(winner);
        self.status = GameStatus::Finished;
        self.turn_deadline_ms = None;
        self.last_event = Some(GameEvent::Resigned { player, winner });
        Ok(())
    }

    pub fn legal_moves(&self, player: usize) -> Vec<Move> {
        if self.status != GameStatus::InProgress || player != self.turn_player {
            return Vec::new();
        }
        let mut moves = Vec::new();
        for (card, source) in self.available_cards(player) {
            for target in all_targets(player) {
                if self.play_is_legal(player, card, source, &target) {
                    moves.push(Move::Play { card, target });
                }
            }
        }
        if self.must_discard(player) {
            if let Some(card) = self.players[player].staged_hand {
                moves.push(Move::DiscardToWaste { card });
            }
        }
        if self.can_flip_waste(player) {
            moves.push(Move::FlipWasteIntoHand);
        }
        if self.can_draw_from_hand(player) {
            moves.push(Move::DrawFromHand);
        }
        moves
    }

    /// Cards `player` may move right now with where each one comes from.
    /// A drawn (staged) card is exclusive: nothing else may move until it is played or discarded.
    fn available_cards(&self, player: usize) -> Vec<(Card, CardSource)> {
        let me = &self.players[player];
        if let Some(card) = me.staged_hand {
            return vec![(card, CardSource::StagedHand)];
        }
        let mut cards: Vec<(Card, CardSource)> = self
            .houses
            .iter()
            .enumerate()
            .filter_map(|(i, house)| house.last().map(|&top| (top, CardSource::House(i))))
            .collect();
        if let Some(&top) = me.reserve.last() {
            cards.push((top, CardSource::Reserve));
        }
        cards
    }

    fn source_of(&self, player: usize, card: Card) -> Option<CardSource> {
        self.available_cards(player)
            .into_iter()
            .find(|(available, _)| *available == card)
            .map(|(_, source)| source)
    }

    /// Whether the reserve top has somewhere to go; if so it blocks drawing and flipping.
    fn reserve_blocks(&self, player: usize) -> bool {
        self.players[player]
            .reserve
            .last()
            .is_some_and(|&top| self.card_has_any_play(top, CardSource::Reserve, player))
    }

    /// Flip waste into hand: hand empty, waste non-empty. Reserve blocks if it has a play.
    fn can_flip_waste(&self, player: usize) -> bool {
        let me = &self.players[player];
        me.staged_hand.is_none()
            && me.hand.is_empty()
            && !me.waste.is_empty()
            && !self.reserve_blocks(player)
    }

    /// Draw from hand: hand has cards (flip must have happened first if hand was empty).
    fn can_draw_from_hand(&self, player: usize) -> bool {
        let me = &self.players[player];
        me.staged_hand.is_none() && !me.hand.is_empty() && !self.reserve_blocks(player)
    }

    fn card_has_any_play(&self, card: Card, source: CardSource, player: usize) -> bool {
        all_targets(player)
            .iter()
            .any(|target| self.play_is_legal(player, card, source, target))
    }

    /// Staged hand must be discarded when it has no valid play anywhere.
    fn must_discard(&self, player: usize) -> bool {
        self.players[player]
            .staged_hand
            .is_some_and(|staged| !self.card_has_any_play(staged, CardSource::StagedHand, player))
    }

    /// The single source of truth for whether `card` may move from `source` to `target`.
    fn play_is_legal(
        &self,
        player: usize,
        card: Card,
        source: CardSource,
        target: &ZoneTarget,
    ) -> bool {
        match *target {
            ZoneTarget::Foundation { index } => self.can_play_to_foundation(card, index),
            ZoneTarget::House { index } => {
                self.can_play_to_house(card, index) && !self.is_pointless_house_move(source, index)
            }
            ZoneTarget::OpponentReserve { player: opp } => {
                opponent_of(player) == Some(opp) && self.can_load_opponent_reserve(card, opp)
            }
            ZoneTarget::OpponentWaste { player: opp } => {
                opponent_of(player) == Some(opp) && self.can_load_opponent_waste(card, opp)
            }
        }
    }

    /// Moving a card back onto its own house, or shuffling a lone house card
    /// into another empty house, changes nothing and only burns the clock.
    fn is_pointless_house_move(&self, source: CardSource, target_idx: usize) -> bool {
        let CardSource::House(source_idx) = source else {
            return false;
        };
        if source_idx == target_idx {
            return true;
        }
        let source_is_singleton = self.houses[source_idx].len() == 1;
        let target_is_empty = self.houses.get(target_idx).is_some_and(Vec::is_empty);
        source_is_singleton && target_is_empty
    }

    fn can_play_to_foundation(&self, card: Card, index: usize) -> bool {
        let Some(foundation) = self.foundations.get(index) else {
            return false;
        };
        match foundation.cards.last() {
            None => card.rank == Rank::Ace,
            Some(top) => top.suit == card.suit && top.rank as u8 + 1 == card.rank as u8,
        }
    }

    fn can_play_to_house(&self, card: Card, index: usize) -> bool {
        let Some(house) = self.houses.get(index) else {
            return false;
        };
        match house.last() {
            None => true,
            Some(top) => {
                top.suit.color() != card.suit.color() && top.rank as u8 == card.rank as u8 + 1
            }
        }
    }

    fn can_load_opponent_reserve(&self, card: Card, opp: usize) -> bool {
        self.players
            .get(opp)
            .and_then(|p| p.reserve.last())
            .is_some_and(|top| top.suit == card.suit && rank_adjacent(top.rank, card.rank))
    }

    fn can_load_opponent_waste(&self, card: Card, opp: usize) -> bool {
        self.players
            .get(opp)
            .and_then(|p| p.waste.last())
            .is_some_and(|top| top.suit == card.suit && rank_adjacent(top.rank, card.rank))
    }

    /// Check if the player has any foundation play available right now.
    pub fn has_foundation_play(&self, player: usize) -> bool {
        self.first_foundation_playable_card(player).is_some()
    }

    /// The first available card of `player` that fits on a foundation.
    pub fn first_foundation_playable_card(&self, player: usize) -> Option<Card> {
        if player >= self.players.len() {
            return None;
        }
        self.available_cards(player)
            .into_iter()
            .map(|(card, _)| card)
            .find(|&card| self.fits_any_foundation(card))
    }

    fn fits_any_foundation(&self, card: Card) -> bool {
        (0..FOUNDATION_COUNT).any(|i| self.can_play_to_foundation(card, i))
    }

    /// Validate and apply a move. On error the state is left untouched.
    pub fn apply_move(&mut self, player: usize, mv: Move) -> Result<(), RulesError> {
        if self.status != GameStatus::InProgress {
            return Err(RulesError::GameFinished);
        }
        if player != self.turn_player {
            return Err(RulesError::IllegalMove);
        }
        match mv {
            Move::FlipWasteIntoHand => self.flip_waste(player)?,
            Move::DrawFromHand => self.draw_from_hand(player)?,
            Move::Play { card, target } => self.play(player, card, target)?,
            Move::DiscardToWaste { card } => self.discard(player, card)?,
        }
        if self.status == GameStatus::Finished {
            self.turn_deadline_ms = None;
        } else {
            self.reset_deadline();
        }
        Ok(())
    }

    fn flip_waste(&mut self, player: usize) -> Result<(), RulesError> {
        if !self.can_flip_waste(player) {
            return Err(RulesError::IllegalMove);
        }
        let me = &mut self.players[player];
        std::mem::swap(&mut me.hand, &mut me.waste);
        me.hand.reverse();
        self.last_event = Some(GameEvent::FlipWasteIntoHand { player });
        Ok(())
    }

    fn draw_from_hand(&mut self, player: usize) -> Result<(), RulesError> {
        if !self.can_draw_from_hand(player) {
            return Err(RulesError::IllegalMove);
        }
        // A foundation play was skipped: the opponent steals the turn before
        // any card is revealed, so nothing is left stranded in staged_hand.
        if let Some(missed_card) = self.first_foundation_playable_card(player) {
            self.steal_turn(player, Some(missed_card));
            return Ok(());
        }
        let me = &mut self.players[player];
        me.staged_hand = me.hand.pop();
        self.last_event = Some(GameEvent::DrawFromHand { player });
        Ok(())
    }

    fn play(&mut self, player: usize, card: Card, target: ZoneTarget) -> Result<(), RulesError> {
        // A card that fits a foundation but goes elsewhere is a missed play.
        // Cards revealed by this move don't count: they weren't visible when it was made.
        let triggers_tonj =
            !matches!(target, ZoneTarget::Foundation { .. }) && self.fits_any_foundation(card);
        self.play_card(player, card, target.clone())?;
        self.last_event = Some(GameEvent::CardPlayed {
            player,
            card,
            target,
        });
        self.check_win();
        if self.status == GameStatus::Finished {
            return Ok(());
        }
        if triggers_tonj {
            self.steal_turn(player, Some(card));
        } else if self.legal_moves(player).is_empty() {
            self.end_turn();
        }
        Ok(())
    }

    fn discard(&mut self, player: usize, card: Card) -> Result<(), RulesError> {
        if self.players[player].staged_hand != Some(card) {
            return Err(RulesError::CardNotAvailable);
        }
        if !self.must_discard(player) {
            return Err(RulesError::IllegalMove);
        }
        let me = &mut self.players[player];
        me.staged_hand = None;
        me.waste.push(card);
        self.last_event = Some(GameEvent::Discarded { player, card });
        self.end_turn();
        Ok(())
    }

    /// Hand the turn to the opponent of `offender` as a Tonj penalty.
    fn steal_turn(&mut self, offender: usize, missed_card: Option<Card>) {
        let thief = 1 - offender;
        self.turn_player = thief;
        self.maybe_flip_waste_into_hand(thief);
        self.last_event = Some(GameEvent::Tonj {
            player: thief,
            missed_card,
        });
    }

    /// Move `card` to `target`, validating everything before any mutation.
    fn play_card(
        &mut self,
        player: usize,
        card: Card,
        target: ZoneTarget,
    ) -> Result<(), RulesError> {
        let source = self
            .source_of(player, card)
            .ok_or(RulesError::CardNotAvailable)?;
        if !self.play_is_legal(player, card, source, &target) {
            return Err(RulesError::IllegalMove);
        }
        self.take_available_card(player, source);
        match target {
            ZoneTarget::Foundation { index } => {
                let foundation = &mut self.foundations[index];
                if foundation.suit.is_none() {
                    foundation.suit = Some(card.suit);
                }
                foundation.cards.push(card);
            }
            ZoneTarget::House { index } => self.houses[index].push(card),
            ZoneTarget::OpponentReserve { player: opp } => self.players[opp].reserve.push(card),
            ZoneTarget::OpponentWaste { player: opp } => self.players[opp].waste.push(card),
        }
        Ok(())
    }

    /// Remove the card at an already-validated source.
    fn take_available_card(&mut self, player: usize, source: CardSource) {
        match source {
            CardSource::House(i) => {
                self.houses[i].pop();
            }
            CardSource::Reserve => {
                self.players[player].reserve.pop();
            }
            CardSource::StagedHand => self.players[player].staged_hand = None,
        }
    }

    fn check_win(&mut self) {
        let winner = self.players.iter().position(|p| {
            p.hand.is_empty()
                && p.reserve.is_empty()
                && p.waste.is_empty()
                && p.staged_hand.is_none()
        });
        if let Some(winner) = winner {
            self.status = GameStatus::Finished;
            self.winner = Some(winner);
            self.turn_deadline_ms = None;
            self.last_event = Some(GameEvent::GameEnd { winner });
        }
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

    /// Force end the current turn (timer expiry, breaking house-to-house loops)
    /// and give the next player a fresh clock.
    pub fn force_end_turn(&mut self) {
        if self.status != GameStatus::InProgress {
            return;
        }
        self.end_turn();
        self.reset_deadline();
    }

    /// Fingerprint for loop detection: houses and foundations (the parts that can cycle).
    pub fn loop_fingerprint(&self) -> String {
        let mut s = String::new();
        for house in &self.houses {
            match house.last() {
                Some(c) => s.push_str(&format!("{:?}", (c.suit, c.rank, c.deck_id))),
                None => s.push('E'),
            }
        }
        for f in &self.foundations {
            match f.cards.last() {
                Some(c) => s.push_str(&format!("{:?}", (c.suit, c.rank))),
                None => s.push('E'),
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

/// Every target a player could conceivably aim at (legality is checked separately).
fn all_targets(player: usize) -> Vec<ZoneTarget> {
    let mut targets = Vec::with_capacity(FOUNDATION_COUNT + HOUSE_COUNT + 2);
    targets.extend((0..FOUNDATION_COUNT).map(|index| ZoneTarget::Foundation { index }));
    targets.extend((0..HOUSE_COUNT).map(|index| ZoneTarget::House { index }));
    if let Some(opp) = opponent_of(player) {
        targets.push(ZoneTarget::OpponentReserve { player: opp });
        targets.push(ZoneTarget::OpponentWaste { player: opp });
    }
    targets
}

fn new_player(id: &str, deck_id: u8, reserve: Vec<Card>, hand: Vec<Card>) -> PlayerState {
    PlayerState {
        id: id.to_string(),
        deck_id,
        reserve,
        hand,
        staged_hand: None,
        waste: Vec::new(),
    }
}

fn rank_adjacent(a: Rank, b: Rank) -> bool {
    (a as u8).abs_diff(b as u8) == 1
}

/// Deal: reserve (13), houses (4), hand (35)
fn deal_player(deck: &mut Vec<Card>, reserve_size: usize) -> (Vec<Card>, Vec<Card>, Vec<Card>) {
    let reserve: Vec<Card> = deck.drain(0..reserve_size).collect();
    let houses: Vec<Card> = deck.drain(0..4).collect();
    let hand = std::mem::take(deck);
    (reserve, houses, hand)
}

fn who_starts(reserve_a: &[Card], reserve_b: &[Card]) -> usize {
    let top_a = reserve_a
        .last()
        .map_or(0, |c| c.rank.rank_for_first_player());
    let top_b = reserve_b
        .last()
        .map_or(0, |c| c.rank.rank_for_first_player());
    if top_a <= top_b {
        0
    } else {
        1
    }
}

pub(crate) fn standard_deck(deck_id: u8) -> Vec<Card> {
    let mut cards = Vec::with_capacity(52);
    for suit in [Suit::Clubs, Suit::Diamonds, Suit::Hearts, Suit::Spades] {
        for rank in [
            Rank::Ace,
            Rank::Two,
            Rank::Three,
            Rank::Four,
            Rank::Five,
            Rank::Six,
            Rank::Seven,
            Rank::Eight,
            Rank::Nine,
            Rank::Ten,
            Rank::Jack,
            Rank::Queen,
            Rank::King,
        ] {
            cards.push(Card {
                suit,
                rank,
                deck_id,
            });
        }
    }
    cards
}

#[cfg(test)]
mod tests;
