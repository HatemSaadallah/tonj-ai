/**
 * State diff logging for debugging card movement glitches.
 * Enable with: sessionStorage.setItem('tonj_log_state', '1')
 * Disable with: sessionStorage.removeItem('tonj_log_state')
 */

import type { Card, GameState } from './game-types';

function cardKey(c: Card): string {
  return `${c.suit}-${c.rank}-${c.deck_id}`;
}

type CardLocation =
  | { zone: 'house'; houseIndex: number; stackIndex: number }
  | { zone: 'foundation'; foundIndex: number; stackIndex: number }
  | { zone: 'reserve'; player: number }
  | { zone: 'staged'; player: number }
  | { zone: 'waste'; player: number }
  | { zone: 'hand'; player: number };

function findCardLocation(state: GameState, card: Card): CardLocation | null {
  for (let i = 0; i < (state.houses?.length ?? 0); i++) {
    const house = state.houses[i] ?? [];
    const idx = house.findIndex((c) => c.suit === card.suit && c.rank === card.rank && c.deck_id === card.deck_id);
    if (idx >= 0) return { zone: 'house', houseIndex: i, stackIndex: idx };
  }
  for (let i = 0; i < (state.foundations?.length ?? 0); i++) {
    const f = state.foundations?.[i];
    const cards = f?.cards ?? [];
    const idx = cards.findIndex((c) => c.suit === card.suit && c.rank === card.rank && c.deck_id === card.deck_id);
    if (idx >= 0) return { zone: 'foundation', foundIndex: i, stackIndex: idx };
  }
  for (let p = 0; p < (state.players?.length ?? 0); p++) {
    const player = state.players[p];
    if (!player) continue;
    const staged = player.staged_hand;
    if (staged && staged.suit === card.suit && staged.rank === card.rank && staged.deck_id === card.deck_id) {
      return { zone: 'staged', player: p };
    }
    const waste = player.waste ?? [];
    const wIdx = waste.findIndex((c) => c.suit === card.suit && c.rank === card.rank && c.deck_id === card.deck_id);
    if (wIdx >= 0) return { zone: 'waste', player: p };
    const reserve = player.reserve ?? [];
    const rIdx = reserve.findIndex((c) => c.suit === card.suit && c.rank === card.rank && c.deck_id === card.deck_id);
    if (rIdx >= 0) return { zone: 'reserve', player: p };
  }
  return null;
}

function locStr(loc: CardLocation): string {
  switch (loc.zone) {
    case 'house':
      return `house[${loc.houseIndex}]#${loc.stackIndex}`;
    case 'foundation':
      return `foundation[${loc.foundIndex}]#${loc.stackIndex}`;
    case 'staged':
      return `staged(p${loc.player})`;
    case 'waste':
      return `waste(p${loc.player})`;
    case 'reserve':
      return `reserve(p${loc.player})`;
    case 'hand':
      return `hand(p${loc.player})`;
  }
}

function zoneRank(loc: CardLocation): number {
  // Lower = "further along" (foundation/house better than staged/reserve)
  switch (loc.zone) {
    case 'foundation':
      return 0;
    case 'house':
      return 1;
    case 'staged':
      return 2;
    case 'waste':
      return 3;
    case 'reserve':
      return 4;
    case 'hand':
      return 5;
  }
}

function getAllVisibleCards(state: GameState): Card[] {
  const cards: Card[] = [];
  for (const house of state.houses ?? []) {
    for (const c of house) cards.push(c);
  }
  for (const f of state.foundations ?? []) {
    for (const c of f?.cards ?? []) cards.push(c);
  }
  for (const p of state.players ?? []) {
    if (p?.staged_hand) cards.push(p.staged_hand);
    for (const c of p?.waste ?? []) cards.push(c);
    const reserve = p?.reserve ?? [];
    if (reserve.length) cards.push(reserve[reserve.length - 1]);
  }
  return cards;
}

function dedupeCards(cards: Card[]): Card[] {
  const seen = new Set<string>();
  return cards.filter((c) => {
    const k = cardKey(c);
    if (seen.has(k)) return false;
    seen.add(k);
    return true;
  });
}

/**
 * Log state diff and highlight possible "revert" glitches (card moved back to a "worse" zone).
 */
export function logStateDiff(
  prev: unknown,
  next: unknown,
  version: number,
  kind: 'match_state' | 'match_update' | 'skip',
): void {
  if (sessionStorage.getItem('tonj_log_state') !== '1') return;
  if (kind === 'skip') {
    console.debug(`[Tonj State] SKIP match_update v${version} (older than current)`);
    return;
  }
  if (!prev || !next) return;
  const prevState = prev as GameState;
  const nextState = next as GameState;
  if (!prevState.houses || !nextState.houses) return;

  const prevCards = dedupeCards(getAllVisibleCards(prevState));
  const nextCards = dedupeCards(getAllVisibleCards(nextState));
  const allKeys = new Set(prevCards.map(cardKey).concat(nextCards.map(cardKey)));

  const movements: string[] = [];
  const reverts: string[] = [];

  for (const key of allKeys) {
    const prevCard = prevCards.find((c) => cardKey(c) === key);
    const nextCard = nextCards.find((c) => cardKey(c) === key);
    const prevLoc = prevCard ? findCardLocation(prevState, prevCard) : null;
    const nextLoc = nextCard ? findCardLocation(nextState, nextCard) : null;

    if (!prevLoc && nextLoc) {
      movements.push(`${key} appeared → ${locStr(nextLoc)}`);
    } else if (prevLoc && !nextLoc) {
      movements.push(`${key} left ${locStr(prevLoc)} (now hidden)`);
    } else if (prevLoc && nextLoc) {
      const prevStr = locStr(prevLoc);
      const nextStr = locStr(nextLoc);
      if (prevStr !== nextStr) {
        const moved = `${key}: ${prevStr} → ${nextStr}`;
        movements.push(moved);
        // "Revert" = moved to a higher zone rank (e.g. house→staged, house→reserve)
        if (zoneRank(nextLoc) > zoneRank(prevLoc)) {
          reverts.push(moved);
        }
      }
    }
  }

  const eventInfo = nextState.last_event
    ? ` last_event=${JSON.stringify((nextState.last_event as Record<string, unknown>)?.CardPlayed ?? (nextState.last_event as Record<string, unknown>)?.Discarded ?? nextState.last_event).slice(0, 80)}`
    : '';

  console.groupCollapsed(
    `[Tonj State] ${kind} v${version} turn=${nextState.turn_player}${eventInfo}`,
  );
  if (movements.length) {
    console.debug('Movements:', movements);
  }
  if (reverts.length) {
    console.warn('Possible REVERT (card moved back):', reverts);
  }
  if (movements.length === 0 && reverts.length === 0) {
    console.debug('No visible card movements');
  }
  console.groupEnd();
}
