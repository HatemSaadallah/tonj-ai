import type { KeyboardEvent } from 'react';
import type { Card as CardType, Move, ZoneTarget } from '@/engine/types';
import { cardEquals } from '@/engine/legalMoves';
import type { LegalMove, MoveTarget } from '@/engine/legalMoves';
import {
  moveDiscardToWaste,
  movePlay,
  zoneFoundation,
  zoneHouse,
  zoneOpponentReserve,
  zoneOpponentWaste,
} from '@/engine/moves';
import type { DropZone } from './types';

/** Legal moves that move a specific card somewhere (plays and discards). */
export type CardMove = Extract<LegalMove, { type: 'play' } | { type: 'discard' }>;

function isCardMove(m: LegalMove): m is CardMove {
  return m.type === 'play' || m.type === 'discard';
}

function zoneForTarget(target: MoveTarget): DropZone {
  switch (target.type) {
    case 'foundation':
      return `foundation:${target.index}`;
    case 'house':
      return `house:${target.index}`;
    case 'opponentReserve':
      return `opponentReserve:${target.player}`;
    case 'opponentWaste':
      return `opponentWaste:${target.player}`;
  }
}

function zoneForMove(m: CardMove): DropZone {
  return m.type === 'discard' ? 'waste' : zoneForTarget(m.target);
}

export function movesForCard(card: CardType, legalMoves: LegalMove[]): CardMove[] {
  return legalMoves.filter(isCardMove).filter((m) => cardEquals(m.card, card));
}

export function dropZonesForCard(card: CardType, legalMoves: LegalMove[]): Set<DropZone> {
  return new Set(movesForCard(card, legalMoves).map(zoneForMove));
}

export function findMoveForZone(
  card: CardType,
  zone: DropZone,
  legalMoves: LegalMove[],
): CardMove | undefined {
  return movesForCard(card, legalMoves).find((m) => zoneForMove(m) === zone);
}

function toZoneTarget(target: MoveTarget): ZoneTarget {
  switch (target.type) {
    case 'foundation':
      return zoneFoundation(target.index);
    case 'house':
      return zoneHouse(target.index);
    case 'opponentReserve':
      return zoneOpponentReserve(target.player);
    case 'opponentWaste':
      return zoneOpponentWaste(target.player);
  }
}

export function toServerMove(m: CardMove): Move {
  return m.type === 'discard' ? moveDiscardToWaste(m.card) : movePlay(m.card, toZoneTarget(m.target));
}

/** The `data-zone` attribute of the element a logical drop zone is rendered as. */
export function domZoneFor(zone: DropZone, myIndex: number): string {
  if (zone === 'waste') return `waste-${myIndex}`;
  if (zone.startsWith('opponentWaste:')) return `waste-${zone.slice('opponentWaste:'.length)}`;
  return zone;
}

/** The `data-zone` attribute a server-side target lands on (for animating opponent moves). */
export function domZoneForTarget(target: ZoneTarget): string {
  if ('Foundation' in target) return `foundation:${target.Foundation.index}`;
  if ('House' in target) return `house:${target.House.index}`;
  if ('OpponentReserve' in target) return `opponentReserve:${target.OpponentReserve.player}`;
  return `waste-${target.OpponentWaste.player}`;
}

export function zoneLabel(zone: DropZone, myIndex: number): string {
  if (zone === 'waste') return 'Your waste pile (discard)';
  const [kind, rawIndex] = zone.split(':');
  const index = Number(rawIndex);
  switch (kind) {
    case 'foundation':
      return `Foundation ${index + 1}`;
    case 'house':
      return `House ${index + 1}`;
    case 'opponentReserve':
      return index === myIndex ? 'Your reserve' : "Opponent's reserve";
    default:
      return "Opponent's waste pile";
  }
}

/** Enter and Space activate buttons; anything else is left to the browser. */
export function isActivationKey(e: KeyboardEvent): boolean {
  return e.key === 'Enter' || e.key === ' ';
}
