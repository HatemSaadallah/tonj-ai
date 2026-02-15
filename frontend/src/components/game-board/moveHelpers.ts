import type { Card as CardType } from '../../game-types';
import type { LegalMove } from '../../legal-moves';
import {
  zoneFoundation,
  zoneHouse,
  zoneOpponentReserve,
  zoneOpponentWaste,
} from '../../moves';
import type { DropZone } from './types';

export function cardEq(a: CardType, b: CardType): boolean {
  return a.suit === b.suit && a.rank === b.rank && a.deck_id === b.deck_id;
}

export function legalMovesForCard(card: CardType, legalMoves: LegalMove[]): LegalMove[] {
  return legalMoves.filter(
    (m) => m.type === 'play' && m.card && cardEq(m.card, card),
  );
}

export function dropZonesForCard(card: CardType, legalMoves: LegalMove[]): Set<DropZone> {
  const zones = new Set<DropZone>();
  for (const m of legalMovesForCard(card, legalMoves)) {
    if (!m.target) continue;
    if (m.target.type === 'foundation') zones.add(`foundation:${m.target.index}`);
    if (m.target.type === 'house') zones.add(`house:${m.target.index}`);
    if (m.target.type === 'opponentReserve') zones.add(`opponentReserve:${m.target.player}`);
    if (m.target.type === 'opponentWaste') zones.add(`opponentWaste:${m.target.player}`);
  }
  return zones;
}

export function matchZone(m: LegalMove, zone: DropZone): boolean {
  if (!m.target) return false;
  if (m.target.type === 'foundation' && zone === `foundation:${m.target.index}`) return true;
  if (m.target.type === 'house' && zone === `house:${m.target.index}`) return true;
  if (m.target.type === 'opponentReserve' && zone === `opponentReserve:${m.target.player}`) return true;
  if (m.target.type === 'opponentWaste' && zone === `opponentWaste:${m.target.player}`) return true;
  return false;
}

export const toZoneTarget = (
  t:
    | { type: 'foundation'; index: number }
    | { type: 'house'; index: number }
    | { type: 'opponentReserve' | 'opponentWaste'; player: number },
) => {
  if (t.type === 'foundation') return zoneFoundation(t.index);
  if (t.type === 'house') return zoneHouse(t.index);
  if (t.type === 'opponentReserve') return zoneOpponentReserve(t.player);
  return zoneOpponentWaste(t.player);
};
