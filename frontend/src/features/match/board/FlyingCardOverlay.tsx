import { useState, useEffect, useRef } from 'react';
import type { CSSProperties } from 'react';
import { Card } from '@/shared/components/Card';
import type { FlyingCard } from './types';

const FLIGHT_MS = 350;
/** Small grace period so the card lands before the overlay disappears. */
const SETTLE_MS = 40;
const FLIGHT_EASE = 'cubic-bezier(0.22, 1, 0.36, 1)';

interface FlyingCardOverlayProps {
  flyingCard: FlyingCard;
  getZoneRect: (zone: string) => DOMRect | null;
  onDone: () => void;
}

interface FlightState {
  style: CSSProperties;
  /** True once the card is travelling: starts the lift-and-tilt arc on the inner wrapper. */
  inFlight: boolean;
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
    zIndex: 120,
    pointerEvents: 'none',
    transition: 'none',
    willChange: 'transform',
  };
}

/**
 * Renders a card that flies from its source rect to the destination zone. The outer wrapper
 * travels in a straight line; the inner wrapper lifts, grows and leans mid-flight so the path
 * reads as an arc with a deepening shadow.
 */
export function FlyingCardOverlay({ flyingCard, getZoneRect, onDone }: FlyingCardOverlayProps) {
  const [flight, setFlight] = useState<FlightState>(() => ({
    style: startStyle(flyingCard.fromRect),
    inFlight: false,
  }));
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
      setFlight((prev) => ({
        inFlight: duration > 0,
        style: {
          ...prev.style,
          transform: `translate3d(${deltaX}px, ${deltaY}px, 0)`,
          transition: duration ? `transform ${duration}ms ${FLIGHT_EASE}` : 'none',
          // Lean into the direction of travel.
          ['--flight-tilt' as string]: deltaX >= 0 ? '2.5deg' : '-2.5deg',
        },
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
    <div className="flying-card" style={flight.style} aria-hidden>
      <div className={flight.inFlight ? 'flying-card-arc flying-card-arc-active' : 'flying-card-arc'}>
        <Card card={flyingCard.card} compact />
      </div>
    </div>
  );
}
