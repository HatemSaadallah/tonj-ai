import type { DragEvent } from 'react';
import type { Card as CardType, GameState } from '../../game-types';
import { Card } from '../Card';
import type { DropZone } from './types';

interface CenterAreaProps {
  state: GameState;
  isTonjCard?: (card: CardType) => boolean;
  renderDraggableCard: (
    card: CardType,
    CardComp: typeof Card,
    handleDragStart: (card: CardType, e: DragEvent<HTMLDivElement>) => void,
    compact?: boolean,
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

function HouseColumn({
  indices,
  state,
  isTonjCard,
  renderDraggableCard,
  handleDragStart,
  zoneClass,
  dropProps,
  handleDragOver,
  handleDrop,
}: CenterAreaProps & { indices: number[] }) {
  return (
    <div className="game-houses-col">
      {indices.map((i) => {
        const zone: DropZone = `house:${i}`;
        const cards = state.houses?.[i] ?? [];
        return (
          <div
            key={`h-${i}`}
            className={`game-pile game-house ${zoneClass(zone)}`}
            {...dropProps(zone, handleDragOver, handleDrop)}
          >
            {cards.length > 0 ? (
              <div className="house-stack">
                {cards.length > 1 && <span className="house-count">{cards.length}</span>}
                <div className="house-cards">
                    {cards.map((c, ci) => (
                    <div
                      key={`${c.suit}-${c.rank}-${c.deck_id}`}
                      className="house-card-wrapper"
                      style={{ '--card-index': ci } as React.CSSProperties}
                    >
                      {ci === cards.length - 1
                        ? renderDraggableCard(c, Card, handleDragStart)
                        : <Card card={c} compact highlightError={isTonjCard?.(c)} />}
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
  return (
    <div className="game-center">
      <div className="game-center-layout">
        {/* Left: houses 0–3 */}
        <HouseColumn {...props} indices={[0, 1, 2, 3]} />

        {/* Center: 4x2 foundations */}
        <div className="game-center-2x4">
          {state.foundations?.slice(0, 8).map((f, i) => {
            const zone: DropZone = `foundation:${i}`;
            const topCard = f?.cards?.length ? f.cards[f.cards.length - 1] : null;
            return (
              <div
                key={`f-${i}`}
                className={`game-pile game-foundation ${zoneClass(zone)}`}
                {...dropProps(zone, handleDragOver, handleDrop)}
              >
                {topCard ? (
                  <Card card={topCard} compact highlightError={props.isTonjCard?.(topCard)} />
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
        <HouseColumn {...props} indices={[4, 5, 6, 7]} />
      </div>
    </div>
  );
}
