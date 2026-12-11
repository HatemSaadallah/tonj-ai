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

export interface Foundation {
  suit: Suit | null;
  cards: Card[];
}

export type GameStatus = 'WaitingForPlayers' | 'InProgress' | 'Finished';

export interface RulesConfig {
  reserve_size: number;
}

export type ZoneTarget =
  | { House: { index: number } }
  | { Foundation: { index: number } }
  | { OpponentReserve: { player: number } }
  | { OpponentWaste: { player: number } };

/** Serde's external tagging: unit variants are bare strings, struct variants are objects. */
export type Move =
  | 'FlipWasteIntoHand'
  | 'DrawFromHand'
  | { Play: { card: Card; target: ZoneTarget } }
  | { DiscardToWaste: { card: Card } };

export type GameEvent =
  | { CardPlayed: { player: number; card: Card; target: ZoneTarget } }
  | { Discarded: { player: number; card: Card } }
  | { FlipWasteIntoHand: { player: number } }
  | { DrawFromHand: { player: number } }
  | { Tonj: { player: number; missed_card: Card | null } }
  | { TurnPassed: { next_player: number } }
  | { Resigned: { player: number; winner: number } }
  | { GameEnd: { winner: number } };

/** One player's state as the server shows it to the viewer (hidden cards are only counted). */
export interface ViewerPlayerState {
  name: string;
  deck_id: number;
  reserve_top: Card | null;
  reserve_count: number;
  hand_count: number;
  staged_hand: Card | null;
  waste_top: Card | null;
  waste_count: number;
}

export type MatchMode = 'pvp' | 'pvai';

export interface ViewerGameState {
  config: RulesConfig;
  status: GameStatus;
  turn_player: number;
  winner: number | null;
  viewer_index: number;
  mode: MatchMode;
  invite_code: string;
  ai_profile: string | null;
  players: ViewerPlayerState[];
  houses: Card[][];
  foundations: Foundation[];
  last_event: GameEvent | null;
  /** Server clock (ms) when the current turn expires. null if the game is not in progress. */
  turn_deadline_ms: number | null;
  /** Server clock (ms) when this state was sent; used to correct client clock skew. */
  server_now_ms: number;
}

export type ClientMessage =
  | { kind: 'play_move'; payload: Move }
  | { kind: 'resign'; payload: Record<string, never> }
  | { kind: 'ping'; payload: Record<string, never> };

export interface MatchUpdatePayload {
  /** The event behind this update is `state.last_event`. */
  state: ViewerGameState;
  version: number;
}

export type ServerMessage =
  | { kind: 'match_state'; payload: ViewerGameState }
  | { kind: 'match_update'; payload: MatchUpdatePayload }
  | { kind: 'pong'; payload: Record<string, never> }
  | { kind: 'error'; payload: { reason: string } };

function isRecord(x: unknown): x is Record<string, unknown> {
  return typeof x === 'object' && x !== null && !Array.isArray(x);
}

/** Shape check for state arriving over the wire; everything past this edge trusts the type. */
export function isViewerGameState(x: unknown): x is ViewerGameState {
  if (!isRecord(x)) return false;
  return (
    Array.isArray(x.players) &&
    Array.isArray(x.foundations) &&
    Array.isArray(x.houses) &&
    typeof x.turn_player === 'number' &&
    typeof x.viewer_index === 'number' &&
    typeof x.status === 'string'
  );
}

/** Parse a raw WebSocket frame into a typed server message, or null if it is malformed. */
export function parseServerMessage(raw: unknown): ServerMessage | null {
  if (!isRecord(raw) || typeof raw.kind !== 'string') return null;
  const payload = raw.payload;
  switch (raw.kind) {
    case 'match_state':
      return isViewerGameState(payload) ? { kind: 'match_state', payload } : null;
    case 'match_update': {
      if (!isRecord(payload) || !isViewerGameState(payload.state)) return null;
      const version = typeof payload.version === 'number' ? payload.version : 0;
      return { kind: 'match_update', payload: { state: payload.state, version } };
    }
    case 'pong':
      return { kind: 'pong', payload: {} };
    case 'error': {
      const reason = isRecord(payload) && typeof payload.reason === 'string' ? payload.reason : 'Server error';
      return { kind: 'error', payload: { reason } };
    }
    default:
      return null;
  }
}
