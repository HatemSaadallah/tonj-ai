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
  reserve: Card[];
  hand: Card[];
  staged_hand: Card | null;
  waste: Card[];
}

export interface Foundation {
  suit: Suit | null;
  cards: Card[];
}

export type GameStatus = 'WaitingForPlayers' | 'InProgress' | 'Finished';

export interface RulesConfig {
  reserve_size: number;
}

export interface GameState {
  config: RulesConfig;
  status: GameStatus;
  turn_player: number;
  players: PlayerState[];
  houses: Card[][];
  foundations: Foundation[];
  last_event: unknown;
  /** Unix timestamp (ms) when the current turn expires. null if game not in progress. */
  turn_deadline_ms: number | null;
}

export type ZoneTarget =
  | { House: { index: number } }
  | { Foundation: { index: number } }
  | { OpponentReserve: { player: number } }
  | { OpponentWaste: { player: number } };

export type Move =
  | 'DrawFromHand'
  | { Play: { card: Card; target: ZoneTarget } }
  | { DiscardToWaste: { card: Card } }
  | 'Resign';

export function isGameState(x: unknown): x is GameState {
  if (!x || typeof x !== 'object') return false;
  const o = x as Record<string, unknown>;
  return (
    Array.isArray(o.players) &&
    Array.isArray(o.foundations) &&
    Array.isArray(o.houses) &&
    typeof o.turn_player === 'number'
  );
}
