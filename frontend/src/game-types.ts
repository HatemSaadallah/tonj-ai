export type Suit = 'Clubs' | 'Diamonds' | 'Hearts' | 'Spades';
export type Rank =
  | 'Ace'
  | 'Two'
  | 'Three'
  | 'Four'
  | 'Five'
  | 'Six'
  | 'Seven'
  | 'Eight'
  | 'Nine'
  | 'Ten'
  | 'Jack'
  | 'Queen'
  | 'King';

export interface Card {
  suit: Suit;
  rank: Rank;
  deck_id: number;
}

export interface PlayerState {
  id: string;
  deck_id: number;
  hand: Card[];
  houses: Card[][];
  fire: Card[];
  stock: Card[];
  discard: Card[];
}

export interface Foundation {
  suit: Suit | null;
  cards: Card[];
}

export type GameStatus = 'WaitingForPlayers' | 'InProgress' | 'Finished';
export type TurnPhase = 'Draw' | 'Play' | 'Discard';

export interface RulesConfig {
  foundations_by_suit: boolean;
  allow_cross_deck_foundations: boolean;
  allow_cross_deck_houses: boolean;
  max_hand: number;
}

export interface GameState {
  config: RulesConfig;
  status: GameStatus;
  turn_player: number;
  phase: TurnPhase;
  players: PlayerState[];
  foundations: Foundation[];
  last_event: unknown;
}

export type ZoneTarget =
  | { House: { player: number; index: number } }
  | { Foundation: { index: number } }
  | { Fire: { player: number } };

export type Move =
  | 'Draw'
  | { Play: { card: Card; target: ZoneTarget } }
  | { DiscardToFire: { card: Card } }
  | { TonjInterrupt: { card: Card; target: ZoneTarget } }
  | 'Resign';

export function isGameState(x: unknown): x is GameState {
  if (!x || typeof x !== 'object') return false;
  const o = x as Record<string, unknown>;
  return (
    Array.isArray(o.players) &&
    Array.isArray(o.foundations) &&
    typeof o.turn_player === 'number' &&
    typeof o.phase === 'string'
  );
}
