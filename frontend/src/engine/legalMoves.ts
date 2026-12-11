/**
 * Client-side mirror of the Rust rules (src/domain/rules.rs), used only to drive the UI.
 * The server stays authoritative; these functions must agree with it so the UI never offers
 * a move the server would reject.
 */
import type { Card, Rank, Suit, ViewerGameState } from './types';

const RANK_ORDER: Record<Rank, number> = {
  Ace: 1,
  Two: 2,
  Three: 3,
  Four: 4,
  Five: 5,
  Six: 6,
  Seven: 7,
  Eight: 8,
  Nine: 9,
  Ten: 10,
  Jack: 11,
  Queen: 12,
  King: 13,
};

const SUIT_COLOR: Record<Suit, 'black' | 'red'> = {
  Clubs: 'black',
  Spades: 'black',
  Diamonds: 'red',
  Hearts: 'red',
};

export type MoveTarget =
  | { type: 'foundation'; index: number }
  | { type: 'house'; index: number }
  | { type: 'opponentReserve'; player: number }
  | { type: 'opponentWaste'; player: number };

export type LegalMove =
  | { type: 'play'; card: Card; target: MoveTarget }
  | { type: 'discard'; card: Card }
  | { type: 'draw' }
  | { type: 'flip_waste' };

/** Where an available card currently sits; house cards carry extra restrictions. */
type CardSource = { kind: 'house'; index: number } | { kind: 'reserve' } | { kind: 'staged' };

interface AvailableCard {
  card: Card;
  source: CardSource;
}

export function cardEquals(a: Card, b: Card): boolean {
  return a.suit === b.suit && a.rank === b.rank && a.deck_id === b.deck_id;
}

/** A string identity for a card, unique across both decks (for React keys and maps). */
export function cardKey(card: Card): string {
  return `${card.suit}-${card.rank}-${card.deck_id}`;
}

function isPlayersTurn(state: ViewerGameState, playerIndex: number): boolean {
  return state.status === 'InProgress' && state.turn_player === playerIndex;
}

function rankAdjacent(a: Rank, b: Rank): boolean {
  return Math.abs(RANK_ORDER[a] - RANK_ORDER[b]) === 1;
}

function canPlayToFoundation(state: ViewerGameState, card: Card, foundationIndex: number): boolean {
  const foundation = state.foundations[foundationIndex];
  if (!foundation) return false;
  const top = foundation.cards[foundation.cards.length - 1];
  if (!top) return card.rank === 'Ace';
  return top.suit === card.suit && RANK_ORDER[card.rank] === RANK_ORDER[top.rank] + 1;
}

function canPlayToHouse(state: ViewerGameState, card: Card, houseIndex: number): boolean {
  const house = state.houses[houseIndex];
  if (!house) return false;
  const top = house[house.length - 1];
  if (!top) return true;
  return SUIT_COLOR[card.suit] !== SUIT_COLOR[top.suit] && RANK_ORDER[card.rank] === RANK_ORDER[top.rank] - 1;
}

/**
 * House-to-house restrictions: a card may not go back onto its own house, and the only card
 * of a house may not move to an empty house (that would just shuffle an empty slot around).
 */
function houseMoveAllowed(state: ViewerGameState, source: CardSource, targetIndex: number): boolean {
  if (source.kind !== 'house') return true;
  if (source.index === targetIndex) return false;
  const sourceIsSingleton = state.houses[source.index]?.length === 1;
  const targetIsEmpty = (state.houses[targetIndex]?.length ?? 0) === 0;
  return !(sourceIsSingleton && targetIsEmpty);
}

function canLoadOpponentReserve(state: ViewerGameState, card: Card, oppIndex: number): boolean {
  const top = state.players[oppIndex]?.reserve_top;
  if (!top) return false;
  return top.suit === card.suit && rankAdjacent(top.rank, card.rank);
}

function canLoadOpponentWaste(state: ViewerGameState, card: Card, oppIndex: number): boolean {
  const top = state.players[oppIndex]?.waste_top;
  if (!top) return false;
  return top.suit === card.suit && rankAdjacent(top.rank, card.rank);
}

/** Mirrors Rust `card_has_any_play`; only used for reserve and staged cards (no house source). */
function cardHasAnyPlay(state: ViewerGameState, card: Card, playerIndex: number): boolean {
  for (let i = 0; i < state.foundations.length; i++) {
    if (canPlayToFoundation(state, card, i)) return true;
  }
  for (let i = 0; i < state.houses.length; i++) {
    if (canPlayToHouse(state, card, i)) return true;
  }
  const oppIndex = 1 - playerIndex;
  return canLoadOpponentReserve(state, card, oppIndex) || canLoadOpponentWaste(state, card, oppIndex);
}

/** If a card was drawn from the hand, only that card can be played. */
function availableCards(state: ViewerGameState, playerIndex: number): AvailableCard[] {
  const me = state.players[playerIndex];
  if (!me) return [];
  if (me.staged_hand) {
    return [{ card: me.staged_hand, source: { kind: 'staged' } }];
  }
  const cards: AvailableCard[] = [];
  state.houses.forEach((house, index) => {
    const top = house[house.length - 1];
    if (top) cards.push({ card: top, source: { kind: 'house', index } });
  });
  if (me.reserve_top) {
    cards.push({ card: me.reserve_top, source: { kind: 'reserve' } });
  }
  return cards;
}

/** Cards from the player's available set that could go to a foundation right now. */
export function getFoundationPlayableCards(state: ViewerGameState, playerIndex: number): Card[] {
  return availableCards(state, playerIndex)
    .map(({ card }) => card)
    .filter((card) => state.foundations.some((_, i) => canPlayToFoundation(state, card, i)));
}

/** Whether the reserve top card still has a valid play (blocks drawing and flipping). */
export function reserveHasPlay(state: ViewerGameState, playerIndex: number): boolean {
  const reserveTop = state.players[playerIndex]?.reserve_top;
  if (!reserveTop) return false;
  return cardHasAnyPlay(state, reserveTop, playerIndex);
}

/** Flip waste into hand: hand empty, waste non-empty, nothing staged, reserve has no play. */
export function canFlipWaste(state: ViewerGameState, playerIndex: number): boolean {
  if (!isPlayersTurn(state, playerIndex)) return false;
  const me = state.players[playerIndex];
  if (!me || me.staged_hand) return false;
  if (reserveHasPlay(state, playerIndex)) return false;
  return me.hand_count === 0 && me.waste_count > 0;
}

/** Draw (reveal) the top hand card: hand non-empty, nothing staged, reserve has no play. */
export function canDrawFromHand(state: ViewerGameState, playerIndex: number): boolean {
  if (!isPlayersTurn(state, playerIndex)) return false;
  const me = state.players[playerIndex];
  if (!me || me.staged_hand) return false;
  if (reserveHasPlay(state, playerIndex)) return false;
  return me.hand_count > 0;
}

/** Any drawn staged card may be dumped to waste (dumping a foundation card triggers Tonj). */
export function canDiscard(state: ViewerGameState, playerIndex: number): boolean {
  if (!isPlayersTurn(state, playerIndex)) return false;
  return Boolean(state.players[playerIndex]?.staged_hand);
}

function playsForCard(state: ViewerGameState, available: AvailableCard, oppIndex: number): LegalMove[] {
  const { card, source } = available;
  const moves: LegalMove[] = [];
  for (let i = 0; i < state.foundations.length; i++) {
    if (canPlayToFoundation(state, card, i)) {
      moves.push({ type: 'play', card, target: { type: 'foundation', index: i } });
    }
  }
  for (let i = 0; i < state.houses.length; i++) {
    if (canPlayToHouse(state, card, i) && houseMoveAllowed(state, source, i)) {
      moves.push({ type: 'play', card, target: { type: 'house', index: i } });
    }
  }
  if (canLoadOpponentReserve(state, card, oppIndex)) {
    moves.push({ type: 'play', card, target: { type: 'opponentReserve', player: oppIndex } });
  }
  if (canLoadOpponentWaste(state, card, oppIndex)) {
    moves.push({ type: 'play', card, target: { type: 'opponentWaste', player: oppIndex } });
  }
  return moves;
}

export function getLegalMoves(state: ViewerGameState, playerIndex: number): LegalMove[] {
  if (!isPlayersTurn(state, playerIndex)) return [];
  const oppIndex = 1 - playerIndex;
  const moves = availableCards(state, playerIndex).flatMap((available) =>
    playsForCard(state, available, oppIndex),
  );

  const staged = state.players[playerIndex]?.staged_hand;
  if (staged && canDiscard(state, playerIndex)) {
    moves.push({ type: 'discard', card: staged });
  }
  if (canFlipWaste(state, playerIndex)) {
    moves.push({ type: 'flip_waste' });
  }
  if (canDrawFromHand(state, playerIndex)) {
    moves.push({ type: 'draw' });
  }
  return moves;
}
