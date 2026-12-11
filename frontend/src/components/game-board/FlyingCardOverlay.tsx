import { useState, useEffect, useRef } from 'react';
import type { CSSProperties } from 'react';
import { Card } from '../Card';
import type { FlyingCard } from './types';

const FLIGHT_MS = 900;
/** Small grace period so the card lands before the overlay disappears. */
const SETTLE_MS = 100;

interface FlyingCardOverlayProps {
  flyingCard: FlyingCard;
  getZoneRect: (zone: string) => DOMRect | null;
  onDone: () => void;
}

function prefersReducedMotion(): boolean {
  return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
}

/** Both rects are viewport coordinates, so the overlay is fixed-positioned in the viewport. */
function startStyle(from: DOMRect): CSSProperties {
  return {
    position: 'fixed',
    left: from.left,
    top: from.top,
    width: from.width,
    height: from.height,
    zIndex: 100,
    pointerEvents: 'none',
    transition: 'none',
    willChange: 'transform',
  };
}

/** Renders a card that flies from its source rect to the destination zone */
export function FlyingCardOverlay({ flyingCard, getZoneRect, onDone }: FlyingCardOverlayProps) {
  const [style, setStyle] = useState<CSSProperties>(() => startStyle(flyingCard.fromRect));
  const onDoneRef = useRef(onDone);

  useEffect(() => {
    onDoneRef.current = onDone;
  });

  useEffect(() => {
    const finish = () => onDoneRef.current();
    const frames: number[] = [];
    const timers: ReturnType<typeof setTimeout>[] = [];
    const reduceMotion = prefersReducedMotion();

    const launch = () => {
      const toRect = getZoneRect(flyingCard.toZone);
      if (!toRect) {
        timers.push(setTimeout(finish, 0));
        return;
      }
      const from = flyingCard.fromRect;
      const deltaX = toRect.left - from.left + (toRect.width - from.width) / 2;
      const deltaY = toRect.top - from.top + (toRect.height - from.height) / 2;
      const duration = reduceMotion ? 0 : FLIGHT_MS;
      setStyle((prev) => ({
        ...prev,
        transform: `translate3d(${deltaX}px, ${deltaY}px, 0)`,
        transition: duration ? `transform ${duration}ms ease-in-out` : 'none',
      }));
      timers.push(setTimeout(finish, duration + SETTLE_MS));
    };
    // Wait two frames so the start position is painted before the transition begins.
    frames.push(requestAnimationFrame(() => frames.push(requestAnimationFrame(launch))));

    return () => {
      frames.forEach(cancelAnimationFrame);
      timers.forEach(clearTimeout);
    };
  }, [flyingCard, getZoneRect]);

  return (
    <div style={style} aria-hidden>
      <Card card={flyingCard.card} compact />
    </div>
  );
}
