import { useEffect, useRef, useState } from 'react';
import type { DragEvent } from 'react';
import type { Card as CardType } from '@/engine/types';
import type { LegalMove } from '@/engine/legalMoves';
import type { AnimateAndMove, DropZone } from '@/features/match/board/types';
import { domZoneFor, findMoveForZone, toServerMove } from '@/features/match/board/moveHelpers';

interface DragAndDropParams {
  myIndex: number;
  legalMoves: LegalMove[];
  animateAndMove: AnimateAndMove;
  clearSelection: () => void;
}

export interface DragHandlers {
  draggingCard: CardType | null;
  /** The legal drop zone currently under the pointer, for the magnetic-lift highlight. */
  dragOverZone: DropZone | null;
  handleDragStart: (card: CardType, e: DragEvent<HTMLDivElement>) => void;
  handleDragEnd: () => void;
  handleDragOver: (zone: DropZone, e: DragEvent<HTMLDivElement>) => void;
  handleDragLeave: (zone: DropZone, e: DragEvent<HTMLDivElement>) => void;
  handleDrop: (zone: DropZone, e: DragEvent<HTMLDivElement>) => void;
}

/**
 * Drag-and-drop logic for moving cards. Handlers are rebuilt each render, so they always
 * see the current legal moves.
 */
export function useDragAndDrop({
  myIndex,
  legalMoves,
  animateAndMove,
  clearSelection,
}: DragAndDropParams): DragHandlers {
  // The ref answers dragover synchronously; the state re-renders drop-target highlights.
  const draggingRef = useRef<CardType | null>(null);
  const [draggingCard, setDraggingCard] = useState<CardType | null>(null);
  const [dragOverZone, setDragOverZone] = useState<DropZone | null>(null);
  const highlightFrameRef = useRef<number | null>(null);

  const cancelHighlightFrame = () => {
    if (highlightFrameRef.current !== null) {
      cancelAnimationFrame(highlightFrameRef.current);
      highlightFrameRef.current = null;
    }
  };

  useEffect(() => cancelHighlightFrame, []);

  const stopDragging = () => {
    draggingRef.current = null;
    cancelHighlightFrame();
    setDraggingCard(null);
    setDragOverZone(null);
  };

  const handleDragStart = (card: CardType, e: DragEvent<HTMLDivElement>) => {
    // Firefox will not start a drag without data.
    e.dataTransfer.setData('text/plain', `${card.rank} of ${card.suit}`);
    e.dataTransfer.effectAllowed = 'move';
    draggingRef.current = card;
    clearSelection();
    // Re-rendering inside dragstart can cancel the drag in Chrome, so highlight on the next frame.
    cancelHighlightFrame();
    highlightFrameRef.current = requestAnimationFrame(() => {
      highlightFrameRef.current = null;
      setDraggingCard(card);
    });
  };

  const handleDragOver = (zone: DropZone, e: DragEvent<HTMLDivElement>) => {
    const card = draggingRef.current;
    if (!card || !findMoveForZone(card, zone, legalMoves)) return;
    e.preventDefault();
    e.dataTransfer.dropEffect = 'move';
    // dragover fires continuously; React bails out when the zone is unchanged.
    setDragOverZone(zone);
  };

  const handleDragLeave = (zone: DropZone, e: DragEvent<HTMLDivElement>) => {
    // Moving onto a child of the zone (the card inside it) also fires dragleave; ignore that.
    const next = e.relatedTarget;
    if (next instanceof Node && e.currentTarget.contains(next)) return;
    setDragOverZone((current) => (current === zone ? null : current));
  };

  const handleDrop = (zone: DropZone, e: DragEvent<HTMLDivElement>) => {
    e.preventDefault();
    const card = draggingRef.current;
    stopDragging();
    if (!card) return;
    const move = findMoveForZone(card, zone, legalMoves);
    if (move) {
      animateAndMove(card, domZoneFor(zone, myIndex), toServerMove(move));
    }
  };

  return {
    draggingCard,
    dragOverZone,
    handleDragStart,
    handleDragEnd: stopDragging,
    handleDragOver,
    handleDragLeave,
    handleDrop,
  };
}
