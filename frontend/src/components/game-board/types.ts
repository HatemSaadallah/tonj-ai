import type { Card as CardType, GameState } from '../../game-types';

/** Flying card animation state */
export interface FlyingCard {
  card: CardType;
  fromRect: DOMRect;
  toZone: string;
  id: number;
}

export interface GameBoardProps {
  state: GameState;
  myIndex: number;
  connected: boolean;
  onMove: (payload: unknown) => void;
  /** When set, GameBoard will register animateOnly for AI move animations */
  animationTriggerRef?: React.MutableRefObject<((card: CardType, toZone: string) => void) | null>;
}

/** Encode a drop zone as a string for matching. */
export type DropZone =
  | `foundation:${number}`
  | `house:${number}`
  | `opponentReserve:${number}`
  | `opponentWaste:${number}`
  | 'waste';
