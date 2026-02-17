import { useRef, useState, useCallback } from 'react';
import type { DragEvent } from 'react';
import type { Card as CardType, GameState } from '../../game-types';
import { Card } from '../Card';
import type { DropZone } from './types';
import type { FlyingCard } from './types';
import { cardEq as defaultCardEq } from './moveHelpers';

interface CenterAreaProps {
  state: GameState;
  flyingCards?: FlyingCard[];
  cardEq?: (a: CardType, b: CardType) => boolean;
  hiddenByAnimation?: (card: CardType) => boolean;
  isTonjCard?: (card: CardType) => boolean;
  renderDraggableCard: (
    card: CardType,
    CardComp: typeof Card,
    handleDragStart: (card: CardType, e: DragEvent<HTMLDivElement>) => void,
    compact?: boolean,
    hidden?: boolean,
  ) => React.ReactNode;
  handleDragStart: (card: CardType, e: DragEvent<HTMLDivElement>) => void;
  zoneClass: (zone: DropZone) => string;
  dropProps: (
    zone: DropZone,
    handleDragOver: (zone: DropZone, e: DragEvent<HTMLDivElement>) => void,
    handleDrop: (zone: DropZone, e: DragEvent<HTMLDivElement>) => void,
  ) => Record<string, unknown>;
  handleDragOver: (zone: DropZone, e: DragEvent<HTMLDivElement>) => void;
  handleDrop: (zone: DropZone, e: DragEvent<HTMLDivElement>) => void;
}

const LONG_PRESS_MS = 3000;

function HouseColumn({
  indices,
  state,
  hiddenByAnimation,
  isTonjCard,
  renderDraggableCard,
  handleDragStart,
  zoneClass,
  dropProps,
  handleDragOver,
  handleDrop,
  fannedHouseIndex,
  onHouseLongPressStart,
  onHouseMouseLeave,
}: CenterAreaProps & {
  indices: number[];
  fannedHouseIndex: number | null;
  onHouseLongPressStart: (houseIndex: number) => void;
  onHouseMouseLeave: () => void;
}) {
  const pressTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const clearTimer = useCallback(() => {
    if (pressTimerRef.current) {
      clearTimeout(pressTimerRef.current);
      pressTimerRef.current = null;
    }
  }, []);
  return (
    <div className="game-houses-col">
      {indices.map((i) => {
        const zone: DropZone = `house:${i}`;
        const cards = state.houses?.[i] ?? [];
        const isFanned = fannedHouseIndex === i;
        const handleMouseDown = () => {
          if (cards.length <= 1) return;
          clearTimer();
          pressTimerRef.current = setTimeout(() => {
            pressTimerRef.current = null;
            onHouseLongPressStart(i);
          }, LONG_PRESS_MS);
        };
        const handleMouseUp = clearTimer;
        const handleMouseLeave = () => {
          clearTimer();
          onHouseMouseLeave();
        };
        return (
          <div
            key={`h-${i}`}
            className={`game-pile game-house ${zoneClass(zone)}`}
            {...dropProps(zone, handleDragOver, handleDrop)}
          >
            {cards.length > 0 ? (
              <div
                className={`house-stack ${isFanned ? 'house-stack-fanned' : ''}`}
                onMouseDown={handleMouseDown}
                onMouseUp={handleMouseUp}
                onMouseLeave={handleMouseLeave}
              >
                {cards.length > 1 && <span className="house-count">{cards.length}</span>}
                <div className="house-cards">
                    {cards.map((c, ci) => (
                    <div
                      key={`${c.suit}-${c.rank}-${c.deck_id}`}
                      className="house-card-wrapper"
                      style={{ '--card-index': ci } as React.CSSProperties}
                    >
                      {ci === cards.length - 1
                        ? renderDraggableCard(c, Card, handleDragStart, true, hiddenByAnimation?.(c))
                        : <Card card={c} compact highlightError={isTonjCard?.(c)} hidden={hiddenByAnimation?.(c)} />}
                    </div>
                  ))}
                </div>
              </div>
            ) : (
              <div className="game-pile-empty" />
            )}
          </div>
        );
      })}
    </div>
  );
}

export function CenterArea(props: CenterAreaProps) {
  const { state, zoneClass, dropProps, handleDragOver, handleDrop } = props;
  const [fannedHouseIndex, setFannedHouseIndex] = useState<number | null>(null);
  return (
    <div className="game-center">
      <div className="game-center-layout">
        {/* Left: houses 0–3 */}
        <HouseColumn
          {...props}
          indices={[0, 1, 2, 3]}
          fannedHouseIndex={fannedHouseIndex}
          onHouseLongPressStart={setFannedHouseIndex}
          onHouseMouseLeave={() => setFannedHouseIndex(null)}
        />

        {/* Center: 4x2 foundations */}
        <div className="game-center-2x4">
          {state.foundations?.slice(0, 8).map((f, i) => {
            const zone: DropZone = `foundation:${i}`;
            const topCard = f?.cards?.length ? f.cards[f.cards.length - 1] : null;
            const eq = props.cardEq ?? defaultCardEq;
            const isTopFlyingToHere =
              topCard &&
              props.flyingCards?.some(
                (fc) => eq(fc.card, topCard) && fc.toZone === `foundation:${i}`,
              );
            const displayCard = isTopFlyingToHere && f.cards && f.cards.length >= 2
              ? f.cards[f.cards.length - 2]
              : topCard;
            return (
              <div
                key={`f-${i}`}
                className={`game-pile game-foundation ${zoneClass(zone)}`}
                {...dropProps(zone, handleDragOver, handleDrop)}
              >
                {displayCard ? (
                  <Card
                    card={displayCard}
                    compact
                    highlightError={props.isTonjCard?.(displayCard)}
                    hidden={!isTopFlyingToHere && (props.hiddenByAnimation?.(displayCard) ?? false)}
                  />
                ) : (
                  <div className="game-pile-empty game-foundation-empty">
                    <span>A</span>
                  </div>
                )}
              </div>
            );
          })}
        </div>

        {/* Right: houses 4–7 */}
        <HouseColumn
          {...props}
          indices={[4, 5, 6, 7]}
          fannedHouseIndex={fannedHouseIndex}
          onHouseLongPressStart={setFannedHouseIndex}
          onHouseMouseLeave={() => setFannedHouseIndex(null)}
        />
      </div>
    </div>
  );
}
