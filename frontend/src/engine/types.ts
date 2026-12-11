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
  /** Ranked rating; absent for AI seats and on older servers. */
  elo?: number;
  rank_tier?: string;
}

/** Cards a player still has to clear: reserve, hand, waste and the staged card. */
export function cardsRemaining(player: ViewerPlayerState | undefined): number {
  if (!player) return 0;
  return player.reserve_count + player.hand_count + player.waste_count + (player.staged_hand ? 1 : 0);
}

export type MatchMode = 'pvp' | 'pvai';

export type PlayerTheme = 'velvet' | 'midnight' | 'crimson' | 'oasis';

/** Mirrors `ReactionKind` in src/app/chat.rs, in palette order. */
export const REACTION_KINDS = [
  'applause',
  'fire',
  'laugh',
  'shock',
  'crown',
  'coffee',
  'good_luck',
  'tonj_taunt',
] as const;

export type ReactionKind = (typeof REACTION_KINDS)[number];

/** A PvP table chat line as the server relays it. */
export interface ChatMessage {
  id: string;
  sender_seat: number;
  sender_name: string;
  text: string;
  sent_at_ms: number;
}

/** A quick reaction (emote) one PvP player sent to the table. */
export interface ReactionEvent {
  id: string;
  sender_seat: number;
  sender_name: string;
  kind: ReactionKind;
  sent_at_ms: number;
}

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
  /** The viewer's rating change once a ranked match finishes; null/absent otherwise. */
  elo_delta?: number | null;
  new_elo?: number | null;
}

export type ClientMessage =
  | { kind: 'play_move'; payload: Move }
  | { kind: 'resign'; payload: Record<string, never> }
  | { kind: 'ping'; payload: Record<string, never> }
  | { kind: 'chat_message'; payload: { text: string } }
  | { kind: 'reaction'; payload: { kind: ReactionKind } };

export interface MatchUpdatePayload {
  /** The event behind this update is `state.last_event`. */
  state: ViewerGameState;
  version: number;
}

export type ServerMessage =
  | { kind: 'match_state'; payload: ViewerGameState }
  | { kind: 'match_update'; payload: MatchUpdatePayload }
  | { kind: 'pong'; payload: Record<string, never> }
  | { kind: 'error'; payload: { reason: string } }
  | { kind: 'chat_history'; payload: { messages: ChatMessage[] } }
  | { kind: 'chat_message'; payload: ChatMessage }
  | { kind: 'reaction'; payload: ReactionEvent };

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

function isReactionKind(x: unknown): x is ReactionKind {
  return typeof x === 'string' && (REACTION_KINDS as readonly string[]).includes(x);
}

function isChatMessage(x: unknown): x is ChatMessage {
  return (
    isRecord(x) &&
    typeof x.id === 'string' &&
    typeof x.sender_seat === 'number' &&
    typeof x.sender_name === 'string' &&
    typeof x.text === 'string' &&
    typeof x.sent_at_ms === 'number'
  );
}

function isReactionEvent(x: unknown): x is ReactionEvent {
  return (
    isRecord(x) &&
    typeof x.id === 'string' &&
    typeof x.sender_seat === 'number' &&
    typeof x.sender_name === 'string' &&
    isReactionKind(x.kind) &&
    typeof x.sent_at_ms === 'number'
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
    case 'chat_history': {
      if (!isRecord(payload) || !Array.isArray(payload.messages)) return null;
      return { kind: 'chat_history', payload: { messages: payload.messages.filter(isChatMessage) } };
    }
    case 'chat_message':
      return isChatMessage(payload) ? { kind: 'chat_message', payload } : null;
    case 'reaction':
      return isReactionEvent(payload) ? { kind: 'reaction', payload } : null;
    default:
      return null;
  }
}
