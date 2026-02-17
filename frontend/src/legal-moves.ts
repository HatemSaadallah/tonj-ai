import type { Card, GameState } from './game-types';

const RANK_ORDER: Record<string, number> = {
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

const SUIT_COLOR: Record<string, string> = {
  Clubs: 'black',
  Spades: 'black',
  Diamonds: 'red',
  Hearts: 'red',
};

/** Check if a card has any legal play on the board. */
function cardHasAnyPlay(state: GameState, card: Card, playerIndex: number): boolean {
  const oppIndex = 1 - playerIndex;
  for (let i = 0; i < (state.foundations?.length || 0); i++) {
    if (canPlayToFoundation(state, card, i)) return true;
  }
  for (let i = 0; i < (state.houses?.length || 0); i++) {
    if (canPlayToHouse(state, card, i)) return true;
  }
  if (canLoadOpponentReserve(state, card, oppIndex)) return true;
  if (canLoadOpponentWaste(state, card, oppIndex)) return true;
  return false;
}

/** Cards from the player's available set that can be played to a foundation. */
export function getFoundationPlayableCards(state: GameState, playerIndex: number): Card[] {
  const p = state.players[playerIndex];
  if (!p) return [];
  const cards: Card[] = [];
  if (p.staged_hand) {
    cards.push(p.staged_hand);
  } else {
    state.houses?.forEach((h) => {
      if (h?.length) cards.push(h[h.length - 1]);
    });
    if (p.reserve?.length) cards.push(p.reserve[p.reserve.length - 1]);
  }
  return cards.filter((c) => {
    for (let i = 0; i < (state.foundations?.length || 0); i++) {
      if (canPlayToFoundation(state, c, i)) return true;
    }
    return false;
  });
}

export function cardEquals(a: Card, b: Card): boolean {
  return a.suit === b.suit && a.rank === b.rank && a.deck_id === b.deck_id;
}

/** Whether the reserve top card still has a valid play (blocks drawing). */
export function reserveHasPlay(state: GameState, playerIndex: number): boolean {
  const p = state.players[playerIndex];
  if (!p?.reserve?.length) return false;
  const reserveTop = p.reserve[p.reserve.length - 1];
  return cardHasAnyPlay(state, reserveTop, playerIndex);
}

/** Can flip waste into hand (hand empty, waste has cards). */
export function canFlipWaste(state: GameState, playerIndex: number): boolean {
  if (state.status !== 'InProgress' || state.turn_player !== playerIndex) {
    return false;
  }
  const p = state.players[playerIndex];
  if (p.staged_hand) return false;
  if (reserveHasPlay(state, playerIndex)) return false;
  return p.hand.length === 0 && p.waste.length > 0;
}

/** Can draw (reveal) top card from hand. Hand must have cards. */
export function canDrawFromHand(state: GameState, playerIndex: number): boolean {
  if (state.status !== 'InProgress' || state.turn_player !== playerIndex) {
    return false;
  }
  const p = state.players[playerIndex];
  if (p.staged_hand) return false;
  if (reserveHasPlay(state, playerIndex)) return false;
  return p.hand.length > 0;
}

export function canDiscard(state: GameState, playerIndex: number): boolean {
  if (state.status !== 'InProgress' || state.turn_player !== playerIndex) {
    return false;
  }
  const p = state.players[playerIndex];
  return !!p.staged_hand;
}

function canPlayToFoundation(
  state: GameState,
  card: Card,
  foundationIndex: number
): boolean {
  const f = state.foundations[foundationIndex];
  if (!f) return false;

  if (f.cards.length === 0) {
    return card.rank === 'Ace';
  }
  const top = f.cards[f.cards.length - 1];
  return f.suit === card.suit && RANK_ORDER[card.rank] === RANK_ORDER[top.rank] + 1;
}

function canPlayToHouse(state: GameState, card: Card, houseIndex: number): boolean {
  const house = state.houses[houseIndex];
  if (!house || house.length === 0) return true;

  const top = house[house.length - 1];
  return (
    SUIT_COLOR[card.suit] !== SUIT_COLOR[top.suit] &&
    RANK_ORDER[card.rank] === RANK_ORDER[top.rank] - 1
  );
}

function rankAdjacent(a: string, b: string): boolean {
  return Math.abs(RANK_ORDER[a] - RANK_ORDER[b]) === 1;
}

function canLoadOpponentReserve(
  state: GameState,
  card: Card,
  oppIndex: number
): boolean {
  const opp = state.players[oppIndex]?.reserve;
  if (!opp?.length) return false;
  const top = opp[opp.length - 1];
  return top.suit === card.suit && rankAdjacent(top.rank, card.rank);
}

function canLoadOpponentWaste(
  state: GameState,
  card: Card,
  oppIndex: number
): boolean {
  const opp = state.players[oppIndex]?.waste;
  if (!opp?.length) return false;
  const top = opp[opp.length - 1];
  return top.suit === card.suit && rankAdjacent(top.rank, card.rank);
}

export interface LegalMove {
  type: 'draw' | 'play' | 'discard' | 'flip_waste';
  card?: Card;
  target?: { type: 'foundation'; index: number } | { type: 'house'; index: number } | { type: 'opponentReserve' | 'opponentWaste'; player: number };
}

export function getLegalMoves(state: GameState, playerIndex: number): LegalMove[] {
  const moves: LegalMove[] = [];

  if (state.status !== 'InProgress') return moves;
  if (state.turn_player !== playerIndex) return moves;

  const oppIndex = 1 - playerIndex;

  const me = state.players[playerIndex];

  // If a card was drawn from the hand, only that card can be played.
  const availableCards: Card[] = [];
  if (me?.staged_hand) {
    availableCards.push(me.staged_hand);
  } else {
    state.houses.forEach((h) => {
      if (h.length) availableCards.push(h[h.length - 1]);
    });
    if (me?.reserve?.length) availableCards.push(me.reserve[me.reserve.length - 1]);
  }

  for (const card of availableCards) {
    for (let i = 0; i < (state.foundations?.length || 0); i++) {
      if (canPlayToFoundation(state, card, i)) {
        moves.push({
          type: 'play',
          card,
          target: { type: 'foundation', index: i },
        });
      }
    }
    for (let i = 0; i < (state.houses?.length || 0); i++) {
      if (canPlayToHouse(state, card, i)) {
        moves.push({
          type: 'play',
          card,
          target: { type: 'house', index: i },
        });
      }
    }
    if (canLoadOpponentReserve(state, card, oppIndex)) {
      moves.push({
        type: 'play',
        card,
        target: { type: 'opponentReserve', player: oppIndex },
      });
    }
    if (canLoadOpponentWaste(state, card, oppIndex)) {
      moves.push({
        type: 'play',
        card,
        target: { type: 'opponentWaste', player: oppIndex },
      });
    }
  }

  if (canDiscard(state, playerIndex) && me?.staged_hand) {
    moves.push({ type: 'discard', card: me.staged_hand });
  }

  if (canFlipWaste(state, playerIndex)) {
    moves.push({ type: 'flip_waste' });
  }
  if (canDrawFromHand(state, playerIndex)) {
    moves.push({ type: 'draw' });
  }

  return moves;
}
