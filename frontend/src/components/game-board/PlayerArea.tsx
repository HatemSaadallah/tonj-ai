import type { ViewerGameState } from '../../game-types';
import { Card } from '../Card';
import type { BoardRenderProps } from './types';

interface PlayerAreaProps extends BoardRenderProps {
  state: ViewerGameState;
  playerIdx: number;
  isMe: boolean;
  /** True only for the viewer's own area during the viewer's turn. */
  interactive: boolean;
  timeLeft: number;
  canIDraw: boolean;
  reserveBlocks: boolean;
  onDraw: () => void;
}

/** Placeholder identity for the face-down hand pile; it is never matched against real cards. */
const FACE_DOWN_CARD = { suit: 'Spades', rank: 'Ace', deck_id: 99 } as const;

function playerLabel(state: ViewerGameState, playerIdx: number, isMe: boolean): string {
  if (isMe) return 'You';
  if (state.mode === 'pvai') {
    return state.ai_profile ? `AI (${state.ai_profile})` : 'AI';
  }
  return state.players[playerIdx]?.name || 'Opponent';
}

export function PlayerArea({
  state,
  playerIdx,
  isMe,
  interactive,
  timeLeft,
  canIDraw,
  reserveBlocks,
  onDraw,
  renderInteractiveCard,
  zoneClass,
  dropProps,
  hiddenByAnimation,
  isTonjCard,
}: PlayerAreaProps) {
  const player = state.players[playerIdx];
  const reserveTop = player?.reserve_top ?? null;
  const wasteTop = player?.waste_top ?? null;
  const staged = player?.staged_hand ?? null;
  const handCount = player?.hand_count ?? 0;
  const isActiveTurn = state.status === 'InProgress' && state.turn_player === playerIdx;
  const reserveZone = `opponentReserve:${playerIdx}` as const;
  const wasteZone = isMe ? ('waste' as const) : (`opponentWaste:${playerIdx}` as const);
  const canClickHand = interactive && (canIDraw || reserveBlocks);

  const staticCard = (card: NonNullable<typeof reserveTop>) => (
    <Card card={card} compact highlightError={isTonjCard(card)} hidden={hiddenByAnimation(card)} />
  );

  return (
    <div className={`game-player-area ${isMe ? 'game-me' : 'game-opponent'}`}>
      <div className="game-player-label">
        {playerLabel(state, playerIdx, isMe)}
        {isActiveTurn && (
          <>
            <span className={`game-turn-badge ${isMe ? 'game-turn-mine' : ''}`}>
              {isMe ? 'Your turn' : 'Their turn'}
            </span>
            <span className={`game-timer ${timeLeft <= 5 ? 'game-timer-danger' : ''}`}>{timeLeft}s</span>
          </>
        )}
      </div>
      <div className="game-player-row">
        <div className="game-player-pile">
          <div className="game-pile-label">Reserve ({player?.reserve_count ?? 0})</div>
          <div className={`game-pile game-reserve ${zoneClass(reserveZone)}`} {...dropProps(reserveZone)}>
            {reserveTop ? (
              interactive
                ? renderInteractiveCard(reserveTop, null, hiddenByAnimation(reserveTop))
                : staticCard(reserveTop)
            ) : (
              <div className="game-pile-empty" />
            )}
          </div>
        </div>
        <div className="game-player-pile">
          <div className="game-pile-label">Waste ({player?.waste_count ?? 0})</div>
          <div className={`game-pile game-waste ${zoneClass(wasteZone)}`} {...dropProps(wasteZone)}>
            {wasteTop ? staticCard(wasteTop) : <div className="game-pile-empty" />}
          </div>
        </div>
        <div className="game-player-pile">
          <div className="game-pile-label">Hand ({handCount})</div>
          <div className="game-pile game-hand-pile">
            {staged ? (
              interactive
                ? renderInteractiveCard(staged, null, hiddenByAnimation(staged))
                : staticCard(staged)
            ) : handCount > 0 ? (
              <Card
                card={FACE_DOWN_CARD}
                faceDown
                compact
                label={canClickHand ? 'Draw a card from your hand' : `Hand: ${handCount} cards`}
                onClick={canClickHand ? onDraw : undefined}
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
