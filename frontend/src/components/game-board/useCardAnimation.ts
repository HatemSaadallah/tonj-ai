import { useState, useRef, useCallback } from 'react';
import type { Card as CardType } from '../../game-types';
import { playCardPlace, playCardDiscard, playFoundation } from '../../sounds';
import type { FlyingCard } from './types';

/**
 * Manages flying-card animations.
 * Returns the animation state and helpers to trigger / clean up animations.
 */
export function useCardAnimation(
  boardRef: React.RefObject<HTMLDivElement | null>,
  onMove: (payload: unknown) => void,
) {
  const [flyingCards, setFlyingCards] = useState<FlyingCard[]>([]);
  const flyIdRef = useRef(0);

  /** Find a card element's bounding rect by searching for it in the board */
  const getCardRect = useCallback(
    (card: CardType): DOMRect | null => {
      if (!boardRef.current) return null;
      const els = boardRef.current.querySelectorAll(
        `.game-card[data-suit="${card.suit}"][data-rank="${card.rank}"][data-deck="${card.deck_id}"]`,
      );
      if (els.length > 0) return els[0].getBoundingClientRect();
      return null;
    },
    [boardRef],
  );

  /** Find a zone element's bounding rect */
  const getZoneRect = useCallback(
    (zone: string): DOMRect | null => {
      if (!boardRef.current) return null;
      const el = boardRef.current.querySelector(`[data-zone="${zone}"]`);
      if (el) return el.getBoundingClientRect();
      return null;
    },
    [boardRef],
  );

  /** Launch a flying card animation, then send the move */
  const animateAndMove = useCallback(
    (card: CardType, toZone: string, movePayload: unknown) => {
      if (toZone.startsWith('foundation')) playFoundation();
      else if (toZone.startsWith('waste')) playCardDiscard();
      else playCardPlace();

      const fromRect = getCardRect(card);
      if (!fromRect) {
        onMove(movePayload);
        return;
      }
      const id = ++flyIdRef.current;
      setFlyingCards((prev) => [...prev, { card, fromRect, toZone, id }]);
      setTimeout(() => onMove(movePayload), 50);
    },
    [getCardRect, onMove],
  );

  /** Launch a flying card animation only (no move) — for opponent/AI moves from WebSocket */
  const animateOnly = useCallback(
    (card: CardType, toZone: string) => {
      if (toZone.startsWith('foundation')) playFoundation();
      else if (toZone.startsWith('waste')) playCardDiscard();
      else playCardPlace();

      const fromRect = getCardRect(card);
      if (!fromRect) return;
      const id = ++flyIdRef.current;
      setFlyingCards((prev) => [...prev, { card, fromRect, toZone, id }]);
    },
    [getCardRect],
  );

  /** Remove a flying card after animation completes */
  const removeFlyingCard = useCallback((id: number) => {
    setFlyingCards((prev) => prev.filter((fc) => fc.id !== id));
  }, []);

  return { flyingCards, animateAndMove, animateOnly, removeFlyingCard, getZoneRect };
}
