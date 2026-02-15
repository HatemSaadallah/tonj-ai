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

export function canDraw(state: GameState, playerIndex: number): boolean {
  if (state.status !== 'InProgress' || state.turn_player !== playerIndex || state.phase !== 'Draw') {
    return false;
  }
  const p = state.players[playerIndex];
  return p && p.stock.length > 0;
}

export function canDiscard(state: GameState, playerIndex: number): boolean {
  if (state.status !== 'InProgress' || state.turn_player !== playerIndex || state.phase === 'Draw') {
    return false;
  }
  const p = state.players[playerIndex];
  return p && p.hand.length > 0;
}

function canPlayToFoundation(
  state: GameState,
  playerIndex: number,
  card: Card,
  foundationIndex: number
): boolean {
  const f = state.foundations[foundationIndex];
  if (!f) return false;

  if (!state.config.allow_cross_deck_foundations && card.deck_id !== playerIndex) {
    return false;
  }

  if (f.cards.length === 0) {
    return card.rank === 'Ace';
  }

  if (state.config.foundations_by_suit && f.suit && f.suit !== card.suit) {
    return false;
  }

  const top = f.cards[f.cards.length - 1];
  return RANK_ORDER[card.rank] === RANK_ORDER[top.rank] + 1;
}

function canPlayToHouse(state: GameState, playerIndex: number, card: Card, houseIndex: number): boolean {
  if (!state.config.allow_cross_deck_houses && card.deck_id !== playerIndex) {
    return false;
  }

  const house = state.players[playerIndex]?.houses[houseIndex];
  if (!house) return false;

  if (house.length === 0) {
    return card.rank === 'King';
  }

  const top = house[house.length - 1];
  return (
    SUIT_COLOR[card.suit] !== SUIT_COLOR[top.suit] &&
    RANK_ORDER[card.rank] === RANK_ORDER[top.rank] - 1
  );
}

export interface LegalMove {
  type: 'draw' | 'play' | 'discard' | 'tonj';
  card?: Card;
  target?: { type: 'foundation'; index: number } | { type: 'house'; index: number };
}

export function getLegalMoves(state: GameState, playerIndex: number): LegalMove[] {
  const moves: LegalMove[] = [];

  if (state.status !== 'InProgress') return moves;

  const isMyTurn = state.turn_player === playerIndex;
  const isTonj = !isMyTurn && state.phase !== 'Draw';

  if (isMyTurn) {
    if (state.phase === 'Draw' && canDraw(state, playerIndex)) {
      moves.push({ type: 'draw' });
    }

    if (state.phase === 'Play' || state.phase === 'Discard') {
      const me = state.players[playerIndex];
      for (const card of me.hand) {
        for (let i = 0; i < state.foundations.length; i++) {
          if (canPlayToFoundation(state, playerIndex, card, i)) {
            moves.push({
              type: 'play',
              card,
              target: { type: 'foundation', index: i },
            });
          }
        }
        for (let i = 0; i < 4; i++) {
          if (canPlayToHouse(state, playerIndex, card, i)) {
            moves.push({
              type: 'play',
              card,
              target: { type: 'house', index: i },
            });
          }
        }
      }
      if (canDiscard(state, playerIndex)) {
        moves.push({ type: 'discard', card: me.hand[0] });
      }
    }
  }

  if (isTonj) {
    const me = state.players[playerIndex];
    for (const card of me.hand) {
      for (let i = 0; i < state.foundations.length; i++) {
        if (canPlayToFoundation(state, playerIndex, card, i)) {
          moves.push({
            type: 'tonj',
            card,
            target: { type: 'foundation', index: i },
          });
        }
      }
      for (let i = 0; i < 4; i++) {
        if (canPlayToHouse(state, playerIndex, card, i)) {
          moves.push({
            type: 'tonj',
            card,
            target: { type: 'house', index: i },
          });
        }
      }
    }
  }

  return moves;
}
