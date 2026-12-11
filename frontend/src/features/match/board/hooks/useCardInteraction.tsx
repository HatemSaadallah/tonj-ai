import type { MouseEvent } from 'react';
import type { Card as CardType } from '@/engine/types';
import { cardEquals } from '@/engine/legalMoves';
import type { LegalMove } from '@/engine/legalMoves';
import { playCardFlip } from '@/services/sounds';
import { Card } from '@/shared/components/Card';
import type { AnimateAndMove, CardDisplayOptions, DropZone, DropZoneProps } from '@/features/match/board/types';
import type { DragHandlers } from './useDragAndDrop';
import {
  domZoneFor,
  dropZonesForCard,
  findMoveForZone,
  isActivationKey,
  toServerMove,
  zoneLabel,
} from '@/features/match/board/moveHelpers';

interface CardInteractionParams {
  myIndex: number;
  isMyTurn: boolean;
  legalMoves: LegalMove[];
  stagedCard: CardType | null;
  selectedCard: CardType | null;
  setSelectedCard: (card: CardType | null) => void;
  drag: DragHandlers;
  animateAndMove: AnimateAndMove;
  isTonjCard: (card: CardType) => boolean;
}

const NO_ZONES: ReadonlySet<DropZone> = new Set();

/**
 * Click/keyboard card selection, zone targeting and drop-target highlighting.
 * Works together with useDragAndDrop: whichever card is selected or being dragged
 * lights up the zones it can legally go to.
 */
export function useCardInteraction({
  myIndex,
  isMyTurn,
  legalMoves,
  stagedCard,
  selectedCard,
  setSelectedCard,
  drag,
  animateAndMove,
  isTonjCard,
}: CardInteractionParams) {
  // Any exposed card you're allowed to handle (staged card exclusively, or your reserve & house tops)
  // can be picked up and dragged — even with no legal destination — so draggability never leaks hints.
  const isCardInteractive = (card: CardType): boolean => {
    if (!isMyTurn) return false;
    if (stagedCard !== null) return cardEquals(stagedCard, card);
    return true;
  };

  // A selection that is no longer actionable (turn ended, card moved) is simply ignored.
  const activeSelection = selectedCard && isCardInteractive(selectedCard) ? selectedCard : null;
  const activeCard = drag.draggingCard ?? activeSelection;
  const validZones = activeCard ? dropZonesForCard(activeCard, legalMoves) : NO_ZONES;

  const handleCardClick = (card: CardType, zone: DropZone | null) => {
    const isSelected = activeSelection !== null && cardEquals(activeSelection, card);
    // Clicking a card that sits on a valid target: the enclosing zone's handler plays the selection.
    if (activeSelection && !isSelected && zone && validZones.has(zone)) return;
    if (!isCardInteractive(card)) return;
    playCardFlip();
    setSelectedCard(isSelected ? null : card);
  };

  const handleZoneClick = (zone: DropZone) => {
    if (!activeSelection) return;
    const move = findMoveForZone(activeSelection, zone, legalMoves);
    if (!move) return;
    animateAndMove(activeSelection, domZoneFor(zone, myIndex), toServerMove(move));
    setSelectedCard(null);
  };

  const dropProps = (zone: DropZone): DropZoneProps => {
    // Only valid targets become buttons in the tab order, so keyboard users jump between real options.
    const targetProps = validZones.has(zone)
      ? { role: 'button' as const, tabIndex: 0, 'aria-label': `Move here: ${zoneLabel(zone, myIndex)}` }
      : {};
    return {
      'data-zone': domZoneFor(zone, myIndex),
      ...targetProps,
      onDragOver: (e) => drag.handleDragOver(zone, e),
      onDragLeave: (e) => drag.handleDragLeave(zone, e),
      onDrop: (e) => drag.handleDrop(zone, e),
      onClick: () => handleZoneClick(zone),
      onKeyDown: (e) => {
        if (!isActivationKey(e)) return;
        e.preventDefault();
        handleZoneClick(zone);
      },
    };
  };

  const renderInteractiveCard = (
    card: CardType,
    zone: DropZone | null,
    hidden: boolean,
    display?: CardDisplayOptions,
  ) => {
    const interactive = isCardInteractive(card);
    const isDragging = drag.draggingCard !== null && cardEquals(drag.draggingCard, card);
    return (
      <Card
        card={card}
        compact
        draggable={interactive}
        dragging={isDragging}
        selected={activeSelection !== null && cardEquals(activeSelection, card)}
        highlightError={isTonjCard(card)}
        hidden={hidden}
        stackCount={display?.stackCount}
        revealAnim={display?.revealAnim}
        onClick={interactive ? () => handleCardClick(card, zone) : undefined}
        onDragStart={interactive ? (e) => drag.handleDragStart(card, e) : undefined}
      />
    );
  };

  const handleBoardClick = (e: MouseEvent<HTMLDivElement>) => {
    const target = e.target as HTMLElement;
    if (target.closest('.game-card') || target.closest('.game-btn') || target.closest('.game-pile')) return;
    setSelectedCard(null);
  };

  return { handleBoardClick, dropProps, renderInteractiveCard };
}
