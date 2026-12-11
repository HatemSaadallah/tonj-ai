import { useCallback, useEffect, useRef, useState } from 'react';
import type { AnimationEvent, CSSProperties } from 'react';
import type { ViewerGameState } from '@/engine/types';
import { cardEquals, cardKey } from '@/engine/legalMoves';
import { Card } from '@/shared/components/Card';
import type { BoardRenderProps, DropZone, FlyingCard } from './types';

interface CenterAreaProps extends BoardRenderProps {
  state: ViewerGameState;
  flyingCards: FlyingCard[];
}

/** Hold this long on a house (mouse or touch) to fan its cards out; double-click also toggles. */
const LONG_PRESS_MS = 450;
const LEFT_HOUSES = [0, 1, 2, 3];
const RIGHT_HOUSES = [4, 5, 6, 7];
const FOUNDATION_SLOTS = 8;

/** A short-lived golden burst on a foundation that just grew. */
interface Sparkle {
  index: number;
  id: string;
}

function foundationCountsKey(state: ViewerGameState): string {
  return state.foundations
    .slice(0, FOUNDATION_SLOTS)
    .map((f) => f.cards.length)
    .join(',');
}

/** Indices whose count went up between two `foundationCountsKey` snapshots. */
function grownFoundations(prevKey: string, nextKey: string): number[] {
  const prev = prevKey.split(',').map(Number);
  return nextKey
    .split(',')
    .map(Number)
    .flatMap((count, i) => (count > (prev[i] ?? 0) ? [i] : []));
}

/**
 * Stamps a sparkle whenever a foundation gains a card. Tracked as state during render (React's
 * "adjust state on prop change" pattern), so no effect has to set state synchronously.
 */
function useFoundationSparkles(state: ViewerGameState) {
  const countsKey = foundationCountsKey(state);
  const [prevKey, setPrevKey] = useState(countsKey);
  const [sparkles, setSparkles] = useState<Sparkle[]>([]);
  if (countsKey !== prevKey) {
    setPrevKey(countsKey);
    const grown = grownFoundations(prevKey, countsKey);
    if (grown.length > 0) {
      setSparkles((current) => [
        ...current.filter((s) => !grown.includes(s.index)),
        ...grown.map((index) => ({ index, id: `${countsKey}#${index}` })),
      ]);
    }
  }
  const clearSparkle = useCallback((id: string) => {
    setSparkles((current) => current.filter((s) => s.id !== id));
  }, []);
  return { sparkles, clearSparkle };
}

function FoundationSparkle({ id, onDone }: { id: string; onDone: (id: string) => void }) {
  // Glint animations bubble here too; only the burst's own animation ends the sparkle.
  const handleEnd = (e: AnimationEvent<HTMLSpanElement>) => {
    if (e.target === e.currentTarget) onDone(id);
  };
  return (
    <span className="foundation-sparkle" aria-hidden onAnimationEnd={handleEnd}>
      <span className="foundation-sparkle-ring" />
      <span className="foundation-sparkle-glint foundation-sparkle-glint-n" />
      <span className="foundation-sparkle-glint foundation-sparkle-glint-e" />
      <span className="foundation-sparkle-glint foundation-sparkle-glint-s" />
      <span className="foundation-sparkle-glint foundation-sparkle-glint-w" />
    </span>
  );
}

interface HouseColumnProps extends CenterAreaProps {
  indices: number[];
  /** Right-column houses fan toward the center so they never overflow off-screen. */
  fanLeft: boolean;
  fannedHouseIndex: number | null;
  onToggleFan: (houseIndex: number) => void;
  onUnfan: () => void;
}

function HouseColumn({
  indices,
  fanLeft,
  state,
  hiddenByAnimation,
  isTonjCard,
  renderInteractiveCard,
  dropProps,
  fannedHouseIndex,
  onToggleFan,
  onUnfan,
}: HouseColumnProps) {
  const pressTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const clearTimer = useCallback(() => {
    if (pressTimerRef.current !== null) {
      clearTimeout(pressTimerRef.current);
      pressTimerRef.current = null;
    }
  }, []);

  useEffect(() => clearTimer, [clearTimer]);

  return (
    <div className="game-houses-col">
      {indices.map((i) => {
        const zone: DropZone = `house:${i}`;
        const cards = state.houses[i] ?? [];
        const isFanned = fannedHouseIndex === i;
        const startPress = () => {
          if (cards.length <= 1) return;
          clearTimer();
          pressTimerRef.current = setTimeout(() => {
            pressTimerRef.current = null;
            onToggleFan(i);
          }, LONG_PRESS_MS);
        };
        const handleMouseLeave = () => {
          clearTimer();
          if (isFanned) onUnfan();
        };
        const fanClass = isFanned ? `house-stack-fanned ${fanLeft ? 'house-stack-fanned-left' : ''}` : '';
        return (
          <div key={`h-${i}`} className="game-pile game-house" {...dropProps(zone)}>
            {cards.length > 0 ? (
              <div
                className={`house-stack ${fanClass}`}
                onMouseDown={startPress}
                onMouseUp={clearTimer}
                onMouseLeave={handleMouseLeave}
                onTouchStart={startPress}
                onTouchEnd={clearTimer}
                onTouchCancel={clearTimer}
                onDragStart={clearTimer}
                onDoubleClick={() => {
                  if (cards.length > 1) onToggleFan(i);
                }}
              >
                {cards.length > 1 && (
                  <span className="house-count" title="Hold or double-click to fan out">
                    {cards.length}
                  </span>
                )}
                <div className="house-cards">
                  {cards.map((c, ci) => (
                    <div
                      key={cardKey(c)}
                      className="house-card-wrapper"
                      style={{ '--card-index': ci } as CSSProperties}
                    >
                      {ci === cards.length - 1 ? (
                        renderInteractiveCard(c, zone, hiddenByAnimation(c))
                      ) : (
                        <Card card={c} compact highlightError={isTonjCard(c)} hidden={hiddenByAnimation(c)} />
                      )}
                    </div>
                  ))}
                </div>
              </div>
            ) : (
              <div className="game-pile-empty game-pile-empty-house" />
            )}
          </div>
        );
      })}
    </div>
  );
}

export function CenterArea(props: CenterAreaProps) {
  const { state, flyingCards, dropProps, hiddenByAnimation, isTonjCard } = props;
  const [fannedHouseIndex, setFannedHouseIndex] = useState<number | null>(null);
  const toggleFan = useCallback((houseIndex: number) => {
    setFannedHouseIndex((current) => (current === houseIndex ? null : houseIndex));
  }, []);
  const unfan = useCallback(() => setFannedHouseIndex(null), []);
  const columnProps = { ...props, fannedHouseIndex, onToggleFan: toggleFan, onUnfan: unfan };
  const { sparkles, clearSparkle } = useFoundationSparkles(state);

  return (
    <div className="game-center">
      <div className="game-center-layout">
        <HouseColumn {...columnProps} indices={LEFT_HOUSES} fanLeft={false} />

        <div className="game-center-2x4 foundation-vault">
          {state.foundations.slice(0, FOUNDATION_SLOTS).map((f, i) => {
            const zone: DropZone = `foundation:${i}`;
            const topCard = f.cards[f.cards.length - 1] ?? null;
            // While the top card is still in flight, show the card beneath it.
            const isTopFlyingToHere =
              topCard !== null && flyingCards.some((fc) => cardEquals(fc.card, topCard) && fc.toZone === zone);
            const displayCard = isTopFlyingToHere ? (f.cards[f.cards.length - 2] ?? null) : topCard;
            const displayCount = isTopFlyingToHere ? f.cards.length - 1 : f.cards.length;
            // Burst when the card lands, not when the server state arrives mid-flight.
            const sparkle = isTopFlyingToHere ? undefined : sparkles.find((s) => s.index === i);
            return (
              <div key={`f-${i}`} className="game-pile game-foundation" {...dropProps(zone)}>
                {displayCard ? (
                  <Card
                    card={displayCard}
                    compact
                    stackCount={displayCount}
                    highlightError={isTonjCard(displayCard)}
                    hidden={!isTopFlyingToHere && hiddenByAnimation(displayCard)}
                  />
                ) : (
                  <div className="game-pile-empty game-foundation-empty">
                    <span>A</span>
                  </div>
                )}
                {sparkle && <FoundationSparkle key={sparkle.id} id={sparkle.id} onDone={clearSparkle} />}
              </div>
            );
          })}
        </div>

        <HouseColumn {...columnProps} indices={RIGHT_HOUSES} fanLeft />
      </div>
    </div>
  );
}
