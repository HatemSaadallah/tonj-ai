import type { DragEvent } from 'react';
import type { Card as CardType, GameState } from '../../game-types';
import { Card } from '../Card';
import { moveDrawFromHand } from '../../moves';
import { playCardDraw } from '../../sounds';
import type { DropZone } from './types';

interface PlayerAreaProps {
  state: GameState;
  playerIdx: number;
  isMe: boolean;
  timeLeft: number;
  canIDraw: boolean;
  reserveBlocks: boolean;
  onReserveBlocked: () => void;
  hiddenByAnimation?: (card: CardType) => boolean;
  renderDraggableCard: (
    card: CardType,
    CardComp: typeof Card,
    handleDragStart: (card: CardType, e: DragEvent<HTMLDivElement>) => void,
    compact?: boolean,
    hidden?: boolean,
  ) => React.ReactNode;
  handleCardClick: (card: CardType) => void;
  handleDragStart: (card: CardType, e: DragEvent<HTMLDivElement>) => void;
  zoneClass: (zone: DropZone) => string;
  dropProps: (
    zone: DropZone,
    handleDragOver: (zone: DropZone, e: DragEvent<HTMLDivElement>) => void,
    handleDrop: (zone: DropZone, e: DragEvent<HTMLDivElement>) => void,
  ) => Record<string, unknown>;
  wasteDropProps: (
    playerIdx: number,
    handleDragOver: (zone: DropZone, e: DragEvent<HTMLDivElement>) => void,
    handleDrop: (zone: DropZone, e: DragEvent<HTMLDivElement>) => void,
  ) => Record<string, unknown>;
  handleDragOver: (zone: DropZone, e: DragEvent<HTMLDivElement>) => void;
  handleDrop: (zone: DropZone, e: DragEvent<HTMLDivElement>) => void;
  onMove: (payload: unknown) => void;
  isTonjCard?: (card: CardType) => boolean;
}

export function PlayerArea({
  state,
  playerIdx,
  isMe,
  timeLeft,
  canIDraw,
  reserveBlocks,
  onReserveBlocked,
  hiddenByAnimation,
  renderDraggableCard,
  handleCardClick,
  handleDragStart,
  zoneClass,
  dropProps,
  wasteDropProps,
  handleDragOver,
  handleDrop,
  onMove,
  isTonjCard,
}: PlayerAreaProps) {
  const player = state.players[playerIdx];
  const label = isMe
    ? `Player ${playerIdx + 1} (${player?.id?.startsWith('AI ') ? player.id : 'You'})`
    : `Player ${playerIdx + 1} (${player?.id?.startsWith('AI ') ? player.id : 'Opponent'})`;

  const reserveTop = player?.reserve?.length
    ? player.reserve[player.reserve.length - 1]
    : null;
  const wasteTop = player?.waste?.length
    ? player.waste[player.waste.length - 1]
    : null;
  const isActiveTurn = state.turn_player === playerIdx;

  return (
    <div className={`game-player-area ${isMe ? 'game-me' : 'game-opponent'}`}>
      <div className="game-player-label">
        {label}
        {isActiveTurn && state.status === 'InProgress' && (
          <>
            <span className="game-turn-badge game-turn-mine">Active turn</span>
            <span className={`game-timer ${timeLeft <= 5 ? 'game-timer-danger' : ''}`}>{timeLeft}s</span>
          </>
        )}
      </div>
      <div className="game-player-row">
        {/* Reserve */}
        <div className="game-player-pile">
          <div className="game-pile-label">Reserve ({player?.reserve?.length ?? 0})</div>
          <div
            className={`game-pile game-reserve ${zoneClass(`opponentReserve:${playerIdx}`)}`}
            {...dropProps(`opponentReserve:${playerIdx}`, handleDragOver, handleDrop)}
          >
            {reserveTop ? (
              isActiveTurn
                ? renderDraggableCard(reserveTop, Card, handleDragStart, true, hiddenByAnimation?.(reserveTop))
                : <Card card={reserveTop} compact highlightError={isTonjCard?.(reserveTop)} hidden={hiddenByAnimation?.(reserveTop)} onClick={() => handleCardClick(reserveTop)} />
            ) : (
              <div className="game-pile-empty" />
            )}
          </div>
        </div>
        {/* Waste */}
        <div className="game-player-pile">
          <div className="game-pile-label">Waste ({player?.waste?.length ?? 0})</div>
          <div
            className="game-pile game-waste"
            {...wasteDropProps(playerIdx, handleDragOver, handleDrop)}
          >
            {wasteTop ? (
              <Card card={wasteTop} compact highlightError={isTonjCard?.(wasteTop)} hidden={hiddenByAnimation?.(wasteTop)} onClick={() => handleCardClick(wasteTop)} />
            ) : (
              <div className="game-pile-empty" />
            )}
          </div>
        </div>
        {/* Hand (staged card or draw pile) */}
        <div className="game-player-pile">
          <div className="game-pile-label">Hand ({player?.hand?.length ?? 0})</div>
          <div className="game-pile game-hand-pile">
            {player?.staged_hand ? (
              isActiveTurn
                ? renderDraggableCard(player.staged_hand, Card, handleDragStart, true, hiddenByAnimation?.(player.staged_hand))
                : <Card card={player.staged_hand} compact highlightError={isTonjCard?.(player.staged_hand)} hidden={hiddenByAnimation?.(player.staged_hand)} onClick={() => handleCardClick(player.staged_hand!)} />
            ) : player?.hand?.length ? (
              <Card
                card={{ suit: 'Spades', rank: 'Ace', deck_id: 99 }}
                faceDown
                compact
                onClick={
                  isActiveTurn
                    ? () => {
                        if (reserveBlocks) {
                          onReserveBlocked();
                        } else if (canIDraw) {
                          playCardDraw();
                          onMove(moveDrawFromHand());
                        }
                      }
                    : undefined
                }
              />
            ) : (
              <div className="game-pile-empty" />
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
