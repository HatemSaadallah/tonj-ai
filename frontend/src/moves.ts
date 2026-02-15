import type { Card, ZoneTarget } from './game-types';

export function moveDraw(): unknown {
  return { Draw: null };
}

export function moveResign(): unknown {
  return { Resign: null };
}

export function movePlay(card: Card, target: ZoneTarget): unknown {
  return { Play: { card, target } };
}

export function moveDiscardToFire(card: Card): unknown {
  return { DiscardToFire: { card } };
}

export function moveTonjInterrupt(card: Card, target: ZoneTarget): unknown {
  return { TonjInterrupt: { card, target } };
}

export function zoneHouse(player: number, index: number): ZoneTarget {
  return { House: { player, index } };
}

export function zoneFoundation(index: number): ZoneTarget {
  return { Foundation: { index } };
}

export function zoneFire(player: number): ZoneTarget {
  return { Fire: { player } };
}
