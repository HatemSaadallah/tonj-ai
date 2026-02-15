use rand::seq::SliceRandom;
use rand::thread_rng;
use serde::{Deserialize, Serialize};
use thiserror::Error;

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
    pub foundations_by_suit: bool,
    pub allow_cross_deck_foundations: bool,
    pub allow_cross_deck_houses: bool,
    pub max_hand: usize,
}

impl Default for RulesConfig {
    fn default() -> Self {
        Self {
            foundations_by_suit: true,
            allow_cross_deck_foundations: true,
            allow_cross_deck_houses: true,
            max_hand: 5,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum GameStatus {
    WaitingForPlayers,
    InProgress,
    Finished,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum TurnPhase {
    Draw,
    Play,
    Discard,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerState {
    pub id: String,
    pub deck_id: u8,
    pub hand: Vec<Card>,
    pub houses: [Vec<Card>; 4],
    pub fire: Vec<Card>,
    pub stock: Vec<Card>,
    pub discard: Vec<Card>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Foundation {
    pub suit: Option<Suit>,
    pub cards: Vec<Card>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameState {
    pub config: RulesConfig,
    pub status: GameStatus,
    pub turn_player: usize,
    pub phase: TurnPhase,
    pub players: [PlayerState; 2],
    pub foundations: Vec<Foundation>,
    pub last_event: Option<GameEvent>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum ZoneTarget {
    House { player: usize, index: usize },
    Foundation { index: usize },
    Fire { player: usize },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum Move {
    Draw,
    Play { card: Card, target: ZoneTarget },
    DiscardToFire { card: Card },
    TonjInterrupt { card: Card, target: ZoneTarget },
    Resign,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum GameEvent {
    CardPlayed { player: usize, card: Card, target: ZoneTarget },
    Discarded { player: usize, card: Card },
    Tonj { player: usize, card: Card, target: ZoneTarget },
    TurnPassed { next_player: usize },
    GameEnd { winner: usize },
}

#[derive(Debug, Error)]
pub enum RulesError {
    #[error("illegal move")]
    IllegalMove,
    #[error("card not in hand")]
    CardNotInHand,
    #[error("game already finished")]
    GameFinished,
}

impl GameState {
    pub fn new(player_a: &str, player_b: &str, config: RulesConfig) -> Self {
        let mut deck_a = standard_deck(0);
        let mut deck_b = standard_deck(1);
        deck_a.shuffle(&mut thread_rng());
        deck_b.shuffle(&mut thread_rng());

        let mut player0 = PlayerState {
            id: player_a.to_string(),
            deck_id: 0,
            hand: Vec::new(),
            houses: [Vec::new(), Vec::new(), Vec::new(), Vec::new()],
            fire: Vec::new(),
            stock: deck_a,
            discard: Vec::new(),
        };
        let mut player1 = PlayerState {
            id: player_b.to_string(),
            deck_id: 1,
            hand: Vec::new(),
            houses: [Vec::new(), Vec::new(), Vec::new(), Vec::new()],
            fire: Vec::new(),
            stock: deck_b,
            discard: Vec::new(),
        };

        draw_up_to(&config, &mut player0);
        draw_up_to(&config, &mut player1);

        Self {
            config,
            status: GameStatus::InProgress,
            turn_player: 0,
            phase: TurnPhase::Draw,
            players: [player0, player1],
            foundations: vec![
                Foundation {
                    suit: None,
                    cards: Vec::new(),
                },
                Foundation {
                    suit: None,
                    cards: Vec::new(),
                },
                Foundation {
                    suit: None,
                    cards: Vec::new(),
                },
                Foundation {
                    suit: None,
                    cards: Vec::new(),
                },
            ],
            last_event: None,
        }
    }

    pub fn legal_moves(&self, player: usize) -> Vec<Move> {
        if self.status != GameStatus::InProgress {
            return Vec::new();
        }
        if player != self.turn_player {
            return Vec::new();
        }

        let mut moves = Vec::new();
        let me = &self.players[player];

        match self.phase {
            TurnPhase::Draw => {
                if !me.stock.is_empty() {
                    moves.push(Move::Draw);
                }
            }
            TurnPhase::Play => {
                moves.extend(self.legal_play_moves(player, false));
                if !me.hand.is_empty() {
                    moves.push(Move::DiscardToFire { card: me.hand[0] });
                }
            }
            TurnPhase::Discard => {
                if !me.hand.is_empty() {
                    moves.push(Move::DiscardToFire { card: me.hand[0] });
                }
            }
        }
        moves
    }

    pub fn legal_tonj_moves(&self, player: usize) -> Vec<Move> {
        if self.status != GameStatus::InProgress {
            return Vec::new();
        }
        if player == self.turn_player {
            return Vec::new();
        }
        self.legal_play_moves(player, true)
            .into_iter()
            .map(|mv| match mv {
                Move::Play { card, target } => Move::TonjInterrupt { card, target },
                _ => mv,
            })
            .collect()
    }

    pub fn apply_move(&mut self, player: usize, mv: Move) -> Result<(), RulesError> {
        if self.status != GameStatus::InProgress {
            return Err(RulesError::GameFinished);
        }

        match mv {
            Move::Resign => {
                let winner = 1 - player;
                self.status = GameStatus::Finished;
                self.last_event = Some(GameEvent::GameEnd { winner });
                return Ok(());
            }
            Move::TonjInterrupt { card, target } => {
                if player == self.turn_player {
                    return Err(RulesError::IllegalMove);
                }
                self.play_card(player, card, target.clone(), true)?;
                self.turn_player = player;
                self.phase = TurnPhase::Play;
                self.last_event = Some(GameEvent::Tonj { player, card, target });
                return Ok(());
            }
            _ => {}
        }

        if player != self.turn_player {
            return Err(RulesError::IllegalMove);
        }

        match mv {
            Move::Draw => {
                if self.phase != TurnPhase::Draw {
                    return Err(RulesError::IllegalMove);
                }
                let me = &mut self.players[player];
                if let Some(card) = me.stock.pop() {
                    me.hand.push(card);
                    self.phase = TurnPhase::Play;
                    Ok(())
                } else {
                    Err(RulesError::IllegalMove)
                }
            }
            Move::Play { card, target } => {
                if self.phase == TurnPhase::Draw {
                    return Err(RulesError::IllegalMove);
                }
                self.play_card(player, card, target.clone(), false)?;
                self.last_event = Some(GameEvent::CardPlayed { player, card, target });
                Ok(())
            }
            Move::DiscardToFire { card } => {
                if self.phase == TurnPhase::Draw {
                    return Err(RulesError::IllegalMove);
                }
                self.discard_to_fire(player, card)?;
                self.end_turn();
                Ok(())
            }
            Move::TonjInterrupt { .. } | Move::Resign => Err(RulesError::IllegalMove),
        }
    }

    fn legal_play_moves(&self, player: usize, tonj: bool) -> Vec<Move> {
        let me = &self.players[player];
        let mut moves = Vec::new();
        for &card in &me.hand {
            for (i, _) in self.foundations.iter().enumerate() {
                if self.can_play_to_foundation(player, card, i, tonj) {
                    moves.push(Move::Play {
                        card,
                        target: ZoneTarget::Foundation { index: i },
                    });
                }
            }
            for i in 0..4 {
                if self.can_play_to_house(player, card, i, tonj) {
                    moves.push(Move::Play {
                        card,
                        target: ZoneTarget::House { player, index: i },
                    });
                }
            }
        }
        moves
    }

    fn can_play_to_foundation(
        &self,
        player: usize,
        card: Card,
        index: usize,
        tonj: bool,
    ) -> bool {
        let foundation = &self.foundations[index];
        if !self.config.allow_cross_deck_foundations && card.deck_id != player as u8 {
            return false;
        }
        if let Some(suit) = foundation.suit {
            if self.config.foundations_by_suit && suit != card.suit {
                return false;
            }
        }
        if foundation.cards.is_empty() {
            return card.rank == Rank::Ace && (!tonj || self.phase != TurnPhase::Draw);
        }
        let top = foundation.cards.last().unwrap();
        (top.rank as u8 + 1) == card.rank as u8
    }

    fn can_play_to_house(&self, player: usize, card: Card, index: usize, tonj: bool) -> bool {
        if !self.config.allow_cross_deck_houses && card.deck_id != player as u8 {
            return false;
        }
        if tonj && self.phase == TurnPhase::Draw {
            return false;
        }
        let house = &self.players[player].houses[index];
        if house.is_empty() {
            return card.rank == Rank::King;
        }
        let top = house.last().unwrap();
        top.suit.color() != card.suit.color() && (top.rank as u8) == (card.rank as u8 + 1)
    }

    fn play_card(
        &mut self,
        player: usize,
        card: Card,
        target: ZoneTarget,
        tonj: bool,
    ) -> Result<(), RulesError> {
        if !self.remove_from_hand(player, card) {
            return Err(RulesError::CardNotInHand);
        }
        match target {
            ZoneTarget::Foundation { index } => {
                if !self.can_play_to_foundation(player, card, index, tonj) {
                    return Err(RulesError::IllegalMove);
                }
                let foundation = &mut self.foundations[index];
                if foundation.cards.is_empty() && self.config.foundations_by_suit {
                    foundation.suit = Some(card.suit);
                }
                foundation.cards.push(card);
            }
            ZoneTarget::House { player: owner, index } => {
                if player != owner {
                    return Err(RulesError::IllegalMove);
                }
                if !self.can_play_to_house(player, card, index, tonj) {
                    return Err(RulesError::IllegalMove);
                }
                self.players[player].houses[index].push(card);
            }
            ZoneTarget::Fire { .. } => {
                return Err(RulesError::IllegalMove);
            }
        }
        Ok(())
    }

    fn discard_to_fire(&mut self, player: usize, card: Card) -> Result<(), RulesError> {
        if !self.remove_from_hand(player, card) {
            return Err(RulesError::CardNotInHand);
        }
        self.players[player].fire.push(card);
        self.last_event = Some(GameEvent::Discarded { player, card });
        Ok(())
    }

    fn remove_from_hand(&mut self, player: usize, card: Card) -> bool {
        let me = &mut self.players[player];
        if let Some(pos) = me.hand.iter().position(|c| *c == card) {
            me.hand.remove(pos);
            true
        } else {
            false
        }
    }

    fn end_turn(&mut self) {
        self.turn_player = 1 - self.turn_player;
        self.phase = TurnPhase::Draw;
        self.last_event = Some(GameEvent::TurnPassed {
            next_player: self.turn_player,
        });
    }
}

fn standard_deck(deck_id: u8) -> Vec<Card> {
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

fn draw_up_to(config: &RulesConfig, player: &mut PlayerState) {
    while player.hand.len() < config.max_hand {
        if let Some(card) = player.stock.pop() {
            player.hand.push(card);
        } else {
            break;
        }
    }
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
        game.players[0].hand = vec![ace, two];
        game.phase = TurnPhase::Play;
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

    #[test]
    fn house_builds_descending_alternating_color() {
        let mut game = GameState::new("a", "b", RulesConfig::default());
        let king_spades = Card {
            suit: Suit::Spades,
            rank: Rank::King,
            deck_id: 0,
        };
        let queen_hearts = Card {
            suit: Suit::Hearts,
            rank: Rank::Queen,
            deck_id: 0,
        };
        game.players[0].hand = vec![king_spades, queen_hearts];
        game.phase = TurnPhase::Play;
        game.apply_move(
            0,
            Move::Play {
                card: king_spades,
                target: ZoneTarget::House { player: 0, index: 0 },
            },
        )
        .unwrap();
        game.apply_move(
            0,
            Move::Play {
                card: queen_hearts,
                target: ZoneTarget::House { player: 0, index: 0 },
            },
        )
        .unwrap();
        assert_eq!(game.players[0].houses[0].len(), 2);
    }

    #[test]
    fn tonj_interrupt_switches_turn() {
        let mut game = GameState::new("a", "b", RulesConfig::default());
        game.turn_player = 0;
        game.phase = TurnPhase::Play;
        let ace = Card {
            suit: Suit::Clubs,
            rank: Rank::Ace,
            deck_id: 1,
        };
        game.players[1].hand = vec![ace];
        let mv = Move::TonjInterrupt {
            card: ace,
            target: ZoneTarget::Foundation { index: 0 },
        };
        game.apply_move(1, mv).unwrap();
        assert_eq!(game.turn_player, 1);
    }
}
