import { useRef, useState, useEffect } from 'react';
import { Card } from '../Card';
import type { FlyingCard } from './types';

interface FlyingCardOverlayProps {
  flyingCard: FlyingCard;
  boardRef: React.RefObject<HTMLDivElement | null>;
  getZoneRect: (zone: string) => DOMRect | null;
  onDone: () => void;
}

/** Renders an absolutely-positioned card that flies from source to destination */
export function FlyingCardOverlay({ flyingCard, boardRef, getZoneRect, onDone }: FlyingCardOverlayProps) {
  const elRef = useRef<HTMLDivElement>(null);
  const [style, setStyle] = useState<React.CSSProperties>({});

  useEffect(() => {
    const boardRect = boardRef.current?.getBoundingClientRect();
    if (!boardRect) {
      onDone();
      return;
    }

    const from = flyingCard.fromRect;
    const startX = from.left - boardRect.left;
    const startY = from.top - boardRect.top;

    setStyle({
      position: 'absolute',
      left: startX,
      top: startY,
      width: from.width,
      height: from.height,
      zIndex: 100,
      pointerEvents: 'none',
      transition: 'none',
      opacity: 1,
    });

    requestAnimationFrame(() => {
      requestAnimationFrame(() => {
        const toRect = getZoneRect(flyingCard.toZone);
        if (!toRect || !boardRect) {
          onDone();
          return;
        }

        const endX = toRect.left - boardRect.left + (toRect.width - from.width) / 2;
        const endY = toRect.top - boardRect.top + (toRect.height - from.height) / 2;

        setStyle((prev) => ({
          ...prev,
          left: endX,
          top: endY,
          transition: 'left 0.35s ease-in-out, top 0.35s ease-in-out, opacity 0.1s ease 0.25s',
        }));

        setTimeout(onDone, 400);
      });
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  return (
    <div ref={elRef} style={style}>
      <Card card={flyingCard.card} compact />
    </div>
  );
}
