/**
 * State diff logging for debugging card movement glitches.
 * Enable with: sessionStorage.setItem('tonj_log_state', '1')
 * Disable with: sessionStorage.removeItem('tonj_log_state')
 */

import type { Card, ViewerGameState } from './game-types';
import { cardEquals } from './legal-moves';

export const DEBUG_STORAGE_KEY = 'tonj_log_state';

function cardKey(c: Card): string {
  return `${c.suit}-${c.rank}-${c.deck_id}`;
}

type CardLocation =
  | { zone: 'house'; houseIndex: number; stackIndex: number }
  | { zone: 'foundation'; foundIndex: number; stackIndex: number }
  | { zone: 'reserve'; player: number }
  | { zone: 'staged'; player: number }
  | { zone: 'waste'; player: number };

function findCardLocation(state: ViewerGameState, card: Card): CardLocation | null {
  for (let i = 0; i < state.houses.length; i++) {
    const idx = state.houses[i].findIndex((c) => cardEquals(c, card));
    if (idx >= 0) return { zone: 'house', houseIndex: i, stackIndex: idx };
  }
  for (let i = 0; i < state.foundations.length; i++) {
    const idx = state.foundations[i].cards.findIndex((c) => cardEquals(c, card));
    if (idx >= 0) return { zone: 'foundation', foundIndex: i, stackIndex: idx };
  }
  for (let p = 0; p < state.players.length; p++) {
    const player = state.players[p];
    if (player.staged_hand && cardEquals(player.staged_hand, card)) return { zone: 'staged', player: p };
    if (player.waste_top && cardEquals(player.waste_top, card)) return { zone: 'waste', player: p };
    if (player.reserve_top && cardEquals(player.reserve_top, card)) return { zone: 'reserve', player: p };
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
  }
}

function getAllVisibleCards(state: ViewerGameState): Card[] {
  const cards: Card[] = [];
  for (const house of state.houses) {
    cards.push(...house);
  }
  for (const foundation of state.foundations) {
    cards.push(...foundation.cards);
  }
  for (const player of state.players) {
    if (player.staged_hand) cards.push(player.staged_hand);
    if (player.waste_top) cards.push(player.waste_top);
    if (player.reserve_top) cards.push(player.reserve_top);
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
export function isDebugLoggingEnabled(): boolean {
  try {
    return sessionStorage.getItem(DEBUG_STORAGE_KEY) === '1';
  } catch {
    return false;
  }
}

export function logStateDiff(
  prevState: ViewerGameState | null,
  nextState: ViewerGameState,
  version: number,
  kind: 'match_state' | 'match_update' | 'skip',
): void {
  if (!isDebugLoggingEnabled()) return;
  if (kind === 'skip') {
    console.debug(`[Tonj State] SKIP match_update v${version} (older than current)`);
    return;
  }
  if (!prevState) return;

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
    ? ` last_event=${JSON.stringify(nextState.last_event).slice(0, 80)}`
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
