import { Fragment } from 'react';
import { classNames } from '@/shared/utils/classNames';
import { cardsRemaining } from '@/engine/types';
import type { Card as CardType, ViewerGameState } from '@/engine/types';
import { cardKey } from '@/engine/legalMoves';
import { capitalize } from '@/shared/utils/text';
import { Card } from '@/shared/components/Card';
import { PlayerAvatar } from '@/shared/components/PlayerAvatar';
import type { BoardRenderProps, CardDisplayOptions } from './types';
import { useTurnTimer } from '@/features/match/board/hooks/useTurnTimer';

interface PlayerAreaProps extends BoardRenderProps {
  state: ViewerGameState;
  playerIdx: number;
  isMe: boolean;
  /** True only for the viewer's own area during the viewer's turn. */
  interactive: boolean;
  canIDraw: boolean;
  reserveBlocks: boolean;
  onDraw: () => void;
}

const RING_RADIUS = 13;
const RING_CIRCUMFERENCE = 2 * Math.PI * RING_RADIUS;
const AMBER_SECS = 10;
const DANGER_SECS = 5;

function playerLabel(state: ViewerGameState, playerIdx: number, isMe: boolean): string {
  if (isMe) return 'You';
  const raw = state.players[playerIdx]?.name?.trim() || '';
  if (state.mode === 'pvai') {
    const stripped = raw.replace(/^AI\s+/i, '').trim();
    return stripped || 'Tariq';
  }
  return raw || 'Opponent';
}


/** Placeholder identity for the face-down hand pile; only its deck decides which back is shown. */
function faceDownCard(deckId: number): CardType {
  return { suit: 'Spades', rank: 'Ace', deck_id: deckId };
}

/**
 * Circular countdown for the player whose turn it is. It owns the 100ms timer so only this
 * small ring re-renders on each tick, not the whole board.
 */
function TurnTimerRing({ state, isMe }: { state: ViewerGameState; isMe: boolean }) {
  const { secondsLeft, progress } = useTurnTimer(state, state.viewer_index);
  const phase = secondsLeft <= DANGER_SECS ? 'danger' : secondsLeft <= AMBER_SECS ? 'warn' : 'calm';
  return (
    <span
      className={`turn-ring turn-ring-${phase} ${isMe ? 'turn-ring-mine' : 'turn-ring-theirs'}`}
      role="timer"
      aria-label={`${secondsLeft} seconds left`}
    >
      <svg viewBox="0 0 32 32" aria-hidden focusable="false">
        <circle className="turn-ring-track" cx="16" cy="16" r={RING_RADIUS} />
        <circle
          className="turn-ring-progress"
          cx="16"
          cy="16"
          r={RING_RADIUS}
          strokeDasharray={RING_CIRCUMFERENCE}
          strokeDashoffset={RING_CIRCUMFERENCE * (1 - progress)}
        />
      </svg>
      <span className="turn-ring-value">{secondsLeft}</span>
    </span>
  );
}

export function PlayerArea({
  state,
  playerIdx,
  isMe,
  interactive,
  canIDraw,
  reserveBlocks,
  onDraw,
  renderInteractiveCard,
  dropProps,
  hiddenByAnimation,
  isTonjCard,
}: PlayerAreaProps) {
  const player = state.players[playerIdx];
  const reserveTop = player?.reserve_top ?? null;
  const wasteTop = player?.waste_top ?? null;
  const staged = player?.staged_hand ?? null;
  const reserveCount = player?.reserve_count ?? 0;
  const wasteCount = player?.waste_count ?? 0;
  const handCount = player?.hand_count ?? 0;
  const isActiveTurn = state.status === 'InProgress' && state.turn_player === playerIdx;
  const reserveZone = `opponentReserve:${playerIdx}` as const;
  const wasteZone = isMe ? ('waste' as const) : (`opponentWaste:${playerIdx}` as const);
  const canClickHand = interactive && (canIDraw || reserveBlocks);
  const name = playerLabel(state, playerIdx, isMe);
  const isAi = !isMe && state.mode === 'pvai';
  const aiDiff = isAi && state.ai_profile ? capitalize(state.ai_profile) : null;
  const elo = player?.elo;
  const eloTitle = player?.rank_tier ? `${elo} Elo · ${player.rank_tier}` : `${elo} Elo`;

  const staticCard = (card: CardType, display?: CardDisplayOptions) => (
    <Card
      card={card}
      compact
      highlightError={isTonjCard(card)}
      hidden={hiddenByAnimation(card)}
      stackCount={display?.stackCount}
      revealAnim={display?.revealAnim}
    />
  );
  const pileCard = (card: CardType, display: CardDisplayOptions) =>
    interactive ? renderInteractiveCard(card, null, hiddenByAnimation(card), display) : staticCard(card, display);

  const areaClass = classNames('game-player-area', isMe ? 'game-me' : 'game-opponent', isActiveTurn && 'game-player-active');

  return (
    <div className={areaClass}>
      <div className="game-player-label">
        <PlayerAvatar name={name} isMe={isMe} isAi={isAi} isActive={isActiveTurn} />
        <span className="nameplate-text">
          <span className="nameplate-name-row">
            <span className="nameplate-name">{name}</span>
            {aiDiff && <span className="nameplate-diff">{aiDiff}</span>}
            {elo != null && (
              <span className="nameplate-elo elo-mono" title={eloTitle} aria-label={eloTitle}>
                {elo}
              </span>
            )}
          </span>
          {isActiveTurn ? (
            <span className={`game-turn-badge ${isMe ? 'game-turn-mine' : ''}`}>
              {isMe ? 'Your turn' : `${name}'s turn`}
            </span>
          ) : (
            <span className="nameplate-sub">{cardsRemaining(player)} left</span>
          )}
        </span>
        {isActiveTurn && <TurnTimerRing state={state} isMe={isMe} />}
      </div>
      <div className="game-player-row">
        <div className="game-player-pile">
          <div className="game-pile-label">
            Reserve <span className="game-pile-count">{reserveCount}</span>
          </div>
          <div className="game-pile game-reserve" {...dropProps(reserveZone)}>
            {reserveTop ? (
              pileCard(reserveTop, { stackCount: reserveCount })
            ) : (
              <div className="game-pile-empty game-pile-empty-reserve" />
            )}
          </div>
        </div>
        <div className="game-player-pile">
          <div className="game-pile-label">
            Waste <span className="game-pile-count">{wasteCount}</span>
          </div>
          <div className="game-pile game-waste" {...dropProps(wasteZone)}>
            {wasteTop ? (
              staticCard(wasteTop, { stackCount: wasteCount })
            ) : (
              <div className="game-pile-empty game-pile-empty-waste" />
            )}
          </div>
        </div>
        <div className="game-player-pile">
          <div className="game-pile-label">
            Hand <span className="game-pile-count">{handCount}</span>
          </div>
          <div className="game-pile game-hand-pile">
            {staged ? (
              // Keyed by identity so each newly drawn card remounts and plays its flip-in.
              <Fragment key={cardKey(staged)}>
                {pileCard(staged, { stackCount: handCount + 1, revealAnim: true })}
              </Fragment>
            ) : handCount > 0 ? (
              <Card
                card={faceDownCard(player?.deck_id ?? playerIdx)}
                faceDown
                compact
                stackCount={handCount}
                label={canClickHand ? 'Draw a card from your hand' : `Hand: ${handCount} cards`}
                onClick={canClickHand ? onDraw : undefined}
              />
            ) : (
              <div className="game-pile-empty game-pile-empty-hand" />
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
