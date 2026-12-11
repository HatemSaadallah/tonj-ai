import { useCallback, useEffect, useRef, useState } from 'react';
import type { CSSProperties } from 'react';
import type { ViewerGameState } from '../../game-types';
import { cardEquals } from '../../legal-moves';
import { Card } from '../Card';
import type { BoardRenderProps, DropZone, FlyingCard } from './types';

interface CenterAreaProps extends BoardRenderProps {
  state: ViewerGameState;
  flyingCards: FlyingCard[];
}

/** Hold this long on a house (mouse or touch) to fan its cards out; double-click also toggles. */
const LONG_PRESS_MS = 450;
const LEFT_HOUSES = [0, 1, 2, 3];
const RIGHT_HOUSES = [4, 5, 6, 7];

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
  zoneClass,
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
          <div key={`h-${i}`} className={`game-pile game-house ${zoneClass(zone)}`} {...dropProps(zone)}>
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
                {cards.length > 1 && <span className="house-count">{cards.length}</span>}
                <div className="house-cards">
                  {cards.map((c, ci) => (
                    <div
                      key={`${c.suit}-${c.rank}-${c.deck_id}`}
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
              <div className="game-pile-empty" />
            )}
          </div>
        );
      })}
    </div>
  );
}

export function CenterArea(props: CenterAreaProps) {
  const { state, flyingCards, zoneClass, dropProps, hiddenByAnimation, isTonjCard } = props;
  const [fannedHouseIndex, setFannedHouseIndex] = useState<number | null>(null);
  const toggleFan = useCallback((houseIndex: number) => {
    setFannedHouseIndex((current) => (current === houseIndex ? null : houseIndex));
  }, []);
  const unfan = useCallback(() => setFannedHouseIndex(null), []);
  const columnProps = { ...props, fannedHouseIndex, onToggleFan: toggleFan, onUnfan: unfan };

  return (
    <div className="game-center">
      <div className="game-center-layout">
        <HouseColumn {...columnProps} indices={LEFT_HOUSES} fanLeft={false} />

        <div className="game-center-2x4">
          {state.foundations.slice(0, 8).map((f, i) => {
            const zone: DropZone = `foundation:${i}`;
            const topCard = f.cards[f.cards.length - 1] ?? null;
            // While the top card is still in flight, show the card beneath it.
            const isTopFlyingToHere =
              topCard !== null && flyingCards.some((fc) => cardEquals(fc.card, topCard) && fc.toZone === zone);
            const displayCard = isTopFlyingToHere ? (f.cards[f.cards.length - 2] ?? null) : topCard;
            return (
              <div key={`f-${i}`} className={`game-pile game-foundation ${zoneClass(zone)}`} {...dropProps(zone)}>
                {displayCard ? (
                  <Card
                    card={displayCard}
                    compact
                    highlightError={isTonjCard(displayCard)}
                    hidden={!isTopFlyingToHere && hiddenByAnimation(displayCard)}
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

        <HouseColumn {...columnProps} indices={RIGHT_HOUSES} fanLeft />
      </div>
    </div>
  );
}
