import type { Card, ZoneTarget } from './game-types';

export function moveDrawFromHand(): unknown {
  return { DrawFromHand: null };
}

export function moveResign(): unknown {
  return { Resign: null };
}

export function movePlay(card: Card, target: ZoneTarget): unknown {
  return { Play: { card, target } };
}

export function moveDiscardToWaste(card: Card): unknown {
  return { DiscardToWaste: { card } };
}

export function moveTonjInterrupt(card: Card, target: ZoneTarget): unknown {
  return { TonjInterrupt: { card, target } };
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
