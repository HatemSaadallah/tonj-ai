import type { DragEvent, KeyboardEvent, ReactNode, RefObject } from 'react';
import type { Card as CardType, Move, ViewerGameState } from '../../game-types';

/** Flying card animation state */
export interface FlyingCard {
  card: CardType;
  fromRect: DOMRect;
  /** DOM zone (`data-zone` value) the card flies to. */
  toZone: string;
  id: number;
}

/** Animate a card into a DOM zone, then send the move to the server. */
export type AnimateAndMove = (card: CardType, toZone: string, move: Move) => void;

/** Animate a card into a DOM zone without sending anything (opponent/AI moves). */
export type AnimateOnly = (card: CardType, toZone: string) => void;

export interface GameBoardProps {
  state: ViewerGameState;
  myIndex: number;
  connected: boolean;
  onMove: (move: Move) => void;
  /** When set, GameBoard registers animateOnly here so the page can animate opponent moves. */
  animationTriggerRef?: RefObject<AnimateOnly | null>;
}

/** A logical drop target. 'waste' is always the viewer's own waste pile (discard). */
export type DropZone =
  | `foundation:${number}`
  | `house:${number}`
  | `opponentReserve:${number}`
  | `opponentWaste:${number}`
  | 'waste';

/**
 * Button semantics are only present while the zone is a valid target: an inert container must
 * not announce itself as a disabled button, or the playable card inside it reads as disabled too.
 */
export interface DropZoneProps {
  'data-zone': string;
  role?: 'button';
  tabIndex?: number;
  'aria-label'?: string;
  onDragOver: (e: DragEvent<HTMLDivElement>) => void;
  onDrop: (e: DragEvent<HTMLDivElement>) => void;
  onClick: () => void;
  onKeyDown: (e: KeyboardEvent<HTMLDivElement>) => void;
}

/** Rendering helpers shared by the player areas and the center area. */
export interface BoardRenderProps {
  /** Render a card the viewer might act on; `zone` is the drop zone that contains it, if any. */
  renderInteractiveCard: (card: CardType, zone: DropZone | null, hidden: boolean) => ReactNode;
  zoneClass: (zone: DropZone) => string;
  dropProps: (zone: DropZone) => DropZoneProps;
  hiddenByAnimation: (card: CardType) => boolean;
  isTonjCard: (card: CardType) => boolean;
}
