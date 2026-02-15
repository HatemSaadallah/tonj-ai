import { useRef, type DragEvent } from 'react';
import type { Card as CardType, GameState } from '../../game-types';
import type { LegalMove } from '../../legal-moves';
import { moveDiscardToWaste, movePlay } from '../../moves';
import type { DropZone } from './types';
import { cardEq, dropZonesForCard, legalMovesForCard, matchZone, toZoneTarget } from './moveHelpers';

/**
 * Drag-and-drop logic for moving cards.
 */
export function useDragAndDrop(
  state: GameState,
  legalMovesRef: React.RefObject<LegalMove[]>,
  legalMoves: LegalMove[],
  animateAndMove: (card: CardType, toZone: string, movePayload: unknown) => void,
  setSelectedCard: (card: CardType | null) => void,
) {
  const draggingCardRef = useRef<CardType | null>(null);

  const handleDragStart = (card: CardType, e: DragEvent<HTMLDivElement>) => {
    const zones = dropZonesForCard(card, legalMoves);
    console.log('[DragStart]', card, 'validZones:', [...zones]);
    e.dataTransfer.setData('application/json', JSON.stringify(card));
    e.dataTransfer.effectAllowed = 'move';
    draggingCardRef.current = card;
    setSelectedCard(null);
  };

  const handleDragEnd = () => {
    draggingCardRef.current = null;
  };

  const handleDragOver = (zone: DropZone, e: DragEvent<HTMLDivElement>) => {
    const card = draggingCardRef.current;
    if (!card) return;

    if (zone === 'waste') {
      const ap = state.turn_player;
      const staged = state.players[ap]?.staged_hand;
      if (staged && cardEq(staged, card)) {
        e.preventDefault();
        e.dataTransfer.dropEffect = 'move';
      }
      return;
    }

    const zones = dropZonesForCard(card, legalMovesRef.current);
    if (zones.has(zone)) {
      e.preventDefault();
      e.dataTransfer.dropEffect = 'move';
    }
  };

  const handleDrop = (zone: DropZone, e: DragEvent<HTMLDivElement>) => {
    e.preventDefault();
    draggingCardRef.current = null;

    let card: CardType;
    try {
      card = JSON.parse(e.dataTransfer.getData('application/json'));
    } catch {
      console.warn('[Drop] failed to parse card from dataTransfer');
      return;
    }

    if (zone === 'waste') {
      const ap = state.turn_player;
      const staged = state.players[ap]?.staged_hand;
      if (staged && cardEq(staged, card)) {
        console.log('[Drop] discard to waste', card);
        animateAndMove(card, `waste-${ap}`, moveDiscardToWaste(card));
      }
      return;
    }

    const movesForCard = legalMovesForCard(card, legalMovesRef.current);
    console.log('[Drop]', { zone, card, movesForCard });
    const match = movesForCard.find((m) => matchZone(m, zone));

    if (match?.target) {
      const target = toZoneTarget(match.target);
      const payload = movePlay(card, target);
      console.log('[Drop] sending move', JSON.stringify(payload));
      animateAndMove(card, zone, payload);
    } else {
      console.warn('[Drop] no matching legal move for zone', zone);
    }
  };

  return { handleDragStart, handleDragEnd, handleDragOver, handleDrop, draggingCardRef };
}
