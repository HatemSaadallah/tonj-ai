import { useState, useRef, useCallback, useEffect } from 'react';
import type { RefObject } from 'react';
import type { Card as CardType, Move } from '@/engine/types';
import { playCardPlace, playCardDiscard, playFoundation } from '@/services/sounds';
import type { AnimateAndMove, AnimateOnly, FlyingCard } from '@/features/match/board/types';

/** Lets the flying card mount (and hide the source card) before the server state moves it. */
const SEND_DELAY_MS = 50;

function playLandingSound(toZone: string): void {
  if (toZone.startsWith('foundation')) {
    playFoundation();
  } else if (toZone.startsWith('waste')) {
    playCardDiscard();
  } else {
    playCardPlace();
  }
}

/**
 * Manages flying-card animations.
 * Returns the animation state and helpers to trigger / clean up animations.
 */
export function useCardAnimation(
  boardRef: RefObject<HTMLDivElement | null>,
  onMove: (move: Move) => void,
) {
  const [flyingCards, setFlyingCards] = useState<FlyingCard[]>([]);
  const flyIdRef = useRef(0);
  const sendTimersRef = useRef(new Set<ReturnType<typeof setTimeout>>());

  useEffect(() => {
    const timers = sendTimersRef.current;
    return () => {
      timers.forEach(clearTimeout);
      timers.clear();
    };
  }, []);

  /** Find a card element's bounding rect by searching for it in the board */
  const getCardRect = useCallback(
    (card: CardType): DOMRect | null => {
      const el = boardRef.current?.querySelector(
        `.game-card[data-suit="${card.suit}"][data-rank="${card.rank}"][data-deck="${card.deck_id}"]`,
      );
      return el ? el.getBoundingClientRect() : null;
    },
    [boardRef],
  );

  /** Find a zone element's bounding rect */
  const getZoneRect = useCallback(
    (zone: string): DOMRect | null => {
      const el = boardRef.current?.querySelector(`[data-zone="${zone}"]`);
      return el ? el.getBoundingClientRect() : null;
    },
    [boardRef],
  );

  const launch = useCallback(
    (card: CardType, toZone: string): boolean => {
      const fromRect = getCardRect(card);
      if (!fromRect) return false;
      flyIdRef.current += 1;
      const id = flyIdRef.current;
      setFlyingCards((prev) => [...prev, { card, fromRect, toZone, id }]);
      return true;
    },
    [getCardRect],
  );

  /** Launch a flying card animation, then send the move */
  const animateAndMove: AnimateAndMove = useCallback(
    (card, toZone, move) => {
      playLandingSound(toZone);
      if (!launch(card, toZone)) {
        onMove(move);
        return;
      }
      const timers = sendTimersRef.current;
      const timer = setTimeout(() => {
        timers.delete(timer);
        onMove(move);
      }, SEND_DELAY_MS);
      timers.add(timer);
    },
    [launch, onMove],
  );

  /** Snap a dragged card straight onto its destination with sound and no flight replay. */
  const dropAndMove: AnimateAndMove = useCallback(
    (_card, toZone, move) => {
      playLandingSound(toZone);
      onMove(move);
    },
    [onMove],
  );

  /** Launch a flying card animation only (no move) — for opponent/AI moves from WebSocket */
  const animateOnly: AnimateOnly = useCallback(
    (card, toZone) => {
      playLandingSound(toZone);
      launch(card, toZone);
    },
    [launch],
  );

  /** Remove a flying card after animation completes */
  const removeFlyingCard = useCallback((id: number) => {
    setFlyingCards((prev) => prev.filter((fc) => fc.id !== id));
  }, []);

  return { flyingCards, animateAndMove, dropAndMove, animateOnly, removeFlyingCard, getZoneRect };
}
