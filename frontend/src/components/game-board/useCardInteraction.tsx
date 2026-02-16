import { useState, type DragEvent } from 'react';
import type { Card as CardType, GameState } from '../../game-types';
import type { LegalMove } from '../../legal-moves';
import { moveDiscardToWaste, movePlay } from '../../moves';
import { playCardFlip } from '../../sounds';
import type { DropZone } from './types';
import { cardEq, legalMovesForCard, matchZone, toZoneTarget } from './moveHelpers';

/**
 * Click-based card selection and zone targeting logic.
 * @param isTonjCard - Optional predicate for Tonj highlight (card that should have gone to foundation)
 */
export function useCardInteraction(
  state: GameState,
  legalMoves: LegalMove[],
  animateAndMove: (card: CardType, toZone: string, movePayload: unknown) => void,
  isTonjCard?: (card: CardType) => boolean,
) {
  const [selectedCard, setSelectedCard] = useState<CardType | null>(null);

  const handleCardClick = (card: CardType) => {
    const plays = legalMovesForCard(card, legalMoves);
    console.log('[CardClick]', card, 'plays:', plays);
    playCardFlip();
    if (selectedCard && cardEq(selectedCard, card)) {
      setSelectedCard(null);
    } else {
      setSelectedCard(card);
    }
  };

  const handleZoneClick = (zone: DropZone) => {
    if (!selectedCard) return;

    if (zone === 'waste') {
      const ap = state.turn_player;
      const staged = state.players[ap]?.staged_hand;
      if (staged && cardEq(staged, selectedCard)) {
        animateAndMove(selectedCard, `waste-${ap}`, moveDiscardToWaste(selectedCard));
        setSelectedCard(null);
      }
      return;
    }

    const movesForCard = legalMovesForCard(selectedCard, legalMoves);
    const match = movesForCard.find((m) => matchZone(m, zone));
    if (match?.target) {
      const target = toZoneTarget(match.target);
      animateAndMove(selectedCard, zone, movePlay(selectedCard, target));
      setSelectedCard(null);
    }
  };

  const isCardDraggable = (card: CardType): boolean => {
    return legalMovesForCard(card, legalMoves).length > 0;
  };

  // No zone highlighting
  // eslint-disable-next-line @typescript-eslint/no-unused-vars
  const zoneClass = (_zone: DropZone): string => '';

  /** Drag event props for a drop zone */
  const dropProps = (
    zone: DropZone,
    handleDragOver: (zone: DropZone, e: DragEvent<HTMLDivElement>) => void,
    handleDrop: (zone: DropZone, e: DragEvent<HTMLDivElement>) => void,
  ) => ({
    'data-zone': zone,
    onDragOver: (e: DragEvent<HTMLDivElement>) => handleDragOver(zone, e),
    onDrop: (e: DragEvent<HTMLDivElement>) => handleDrop(zone, e),
    onClick: () => handleZoneClick(zone),
  });

  /** Waste pile: accepts both opponent loading AND own discard */
  const wasteDropProps = (
    playerIdx: number,
    handleDragOver: (zone: DropZone, e: DragEvent<HTMLDivElement>) => void,
    handleDrop: (zone: DropZone, e: DragEvent<HTMLDivElement>) => void,
  ) => {
    const oppWasteZone: DropZone = `opponentWaste:${playerIdx}`;
    return {
      'data-zone': `waste-${playerIdx}`,
      onDragOver: (e: DragEvent<HTMLDivElement>) => {
        handleDragOver('waste', e);
        handleDragOver(oppWasteZone, e);
      },
      onDrop: (e: DragEvent<HTMLDivElement>) => {
        handleDrop('waste', e);
        handleDrop(oppWasteZone, e);
      },
      onClick: () => {
        handleZoneClick('waste');
        handleZoneClick(oppWasteZone);
      },
    };
  };

  /** Render helper for a draggable card */
  const renderDraggableCard = (
    card: CardType,
    CardComp: React.ComponentType<{
      card: CardType;
      compact?: boolean;
      draggable?: boolean;
      selected?: boolean;
      highlightError?: boolean;
      hidden?: boolean;
      onClick?: () => void;
      onDragStart?: (e: DragEvent<HTMLDivElement>) => void;
    }>,
    handleDragStart: (card: CardType, e: DragEvent<HTMLDivElement>) => void,
    compact = true,
    hidden?: boolean,
  ) => {
    const draggable = isCardDraggable(card);
    return (
      <CardComp
        card={card}
        compact={compact}
        draggable={draggable}
        selected={selectedCard ? cardEq(selectedCard, card) : false}
        highlightError={isTonjCard?.(card)}
        hidden={hidden}
        onClick={() => handleCardClick(card)}
        onDragStart={(e) => handleDragStart(card, e)}
      />
    );
  };

  const handleBoardClick = (e: React.MouseEvent<HTMLDivElement>) => {
    const target = e.target as HTMLElement;
    if (target.closest('.game-card') || target.closest('.game-btn') || target.closest('.game-pile')) return;
    setSelectedCard(null);
  };

  return {
    selectedCard,
    setSelectedCard,
    handleCardClick,
    handleZoneClick,
    handleBoardClick,
    isCardDraggable,
    zoneClass,
    dropProps,
    wasteDropProps,
    renderDraggableCard,
  };
}
