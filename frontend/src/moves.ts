import type { Card, Move, ZoneTarget } from './game-types';

export const moveFlipWasteIntoHand = (): Move => 'FlipWasteIntoHand';

export const moveDrawFromHand = (): Move => 'DrawFromHand';

export function movePlay(card: Card, target: ZoneTarget): Move {
  return { Play: { card, target } };
}

export function moveDiscardToWaste(card: Card): Move {
  return { DiscardToWaste: { card } };
}

export function zoneHouse(index: number): ZoneTarget {
  return { House: { index } };
}

export function zoneFoundation(index: number): ZoneTarget {
  return { Foundation: { index } };
}

export function zoneOpponentReserve(player: number): ZoneTarget {
  return { OpponentReserve: { player } };
}

export function zoneOpponentWaste(player: number): ZoneTarget {
  return { OpponentWaste: { player } };
}
