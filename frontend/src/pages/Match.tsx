import { useCallback, useEffect, useRef, useState } from 'react';
import { Link, useNavigate, useParams } from 'react-router-dom';
import { GameBoard } from '../components/GameBoard';
import type { AnimateOnly } from '../components/game-board/types';
import { domZoneForTarget } from '../components/game-board/moveHelpers';
import { EventsLog } from '../components/match/EventsLog';
import { GameEndModal } from '../components/match/GameEndModal';
import { WaitingForOpponent } from '../components/match/WaitingForOpponent';
import type { Card as CardType, GameEvent, ViewerGameState } from '../game-types';
import { canFlipWaste } from '../legal-moves';
import { moveFlipWasteIntoHand } from '../moves';
import { isMuted, playGameOver, setMuted } from '../sounds';
import { isDebugLoggingEnabled } from '../state-diff';
import { useMatchSocket } from '../useMatchSocket';

const TONJ_OVERLAY_MS = 1400;
const ERROR_TOAST_MS = 6000;

interface CardFlight {
  player: number;
  card: CardType;
  zone: string;
}

/** Where a card in a server event flies to, if the event moved a visible card. */
function flightForEvent(event: GameEvent): CardFlight | null {
  if ('CardPlayed' in event) {
    const { player, card, target } = event.CardPlayed;
    return { player, card, zone: domZoneForTarget(target) };
  }
  if ('Discarded' in event) {
    const { player, card } = event.Discarded;
    return { player, card, zone: `waste-${player}` };
  }
  return null;
}

export function Match() {
  const { id } = useParams<{ id: string }>();
  const matchId = id || null;
  const navigate = useNavigate();
  const animationTriggerRef = useRef<AnimateOnly | null>(null);

  // Animate opponent/AI cards from where they were before the new state renders.
  const onBeforeStateUpdate = useCallback(
    (_prev: ViewerGameState | null, next: ViewerGameState, event: GameEvent | null) => {
      if (!event) return;
      const flight = flightForEvent(event);
      if (!flight || flight.player === next.viewer_index) return;
      animationTriggerRef.current?.(flight.card, flight.zone);
    },
    [],
  );
  const { matchState, events, connected, tonjTrigger, lastError, clearError, sendMove, resign } = useMatchSocket(
    matchId,
    { onBeforeStateUpdate },
  );

  const myIndex = matchState?.viewer_index ?? 0;
  const status = matchState?.status ?? null;

  const [dismissedTonj, setDismissedTonj] = useState(0);
  const showTonj = tonjTrigger > dismissedTonj;
  useEffect(() => {
    if (tonjTrigger === 0) return;
    const timer = setTimeout(() => setDismissedTonj(tonjTrigger), TONJ_OVERLAY_MS);
    return () => clearTimeout(timer);
  }, [tonjTrigger]);

  useEffect(() => {
    if (!lastError) return;
    const timer = setTimeout(clearError, ERROR_TOAST_MS);
    return () => clearTimeout(timer);
  }, [lastError, clearError]);

  const [muted, setMutedState] = useState(isMuted);
  const toggleMute = () => {
    const next = !muted;
    setMuted(next);
    setMutedState(next);
  };

  const [confirmingResign, setConfirmingResign] = useState(false);
  const confirmResign = () => {
    resign();
    setConfirmingResign(false);
  };

  const isFinished = status === 'Finished';
  const [dismissedEndFor, setDismissedEndFor] = useState<string | null>(null);
  const showEndModal = isFinished && dismissedEndFor !== matchId;
  const closeEndModal = useCallback(() => setDismissedEndFor(matchId), [matchId]);

  const gameOverPlayedFor = useRef<string | null>(null);
  useEffect(() => {
    if (!isFinished || !matchId || gameOverPlayedFor.current === matchId) return;
    gameOverPlayedFor.current = matchId;
    playGameOver();
  }, [isFinished, matchId]);

  // The rules require flipping the waste into an empty hand; do it for the player automatically.
  const lastAutoFlipRef = useRef('');
  useEffect(() => {
    if (!matchState || !connected) return;
    if (!canFlipWaste(matchState, myIndex)) return;
    const me = matchState.players[myIndex];
    const key = `${matchState.turn_player}-${me?.hand_count ?? 0}-${me?.waste_count ?? 0}`;
    if (lastAutoFlipRef.current === key) return;
    lastAutoFlipRef.current = key;
    sendMove(moveFlipWasteIntoHand());
  }, [matchState, connected, myIndex, sendMove]);

  const [showDebug] = useState(() => import.meta.env.DEV || isDebugLoggingEnabled());

  if (!matchId) {
    return (
      <section>
        <p className="text-slate-300">No match ID</p>
      </section>
    );
  }

  return (
    <section className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <Link to="/" className="text-sm text-sky-400 hover:underline">
            ← Lobby
          </Link>
          <h1 className="text-2xl font-bold">Match</h1>
          <p className="text-xs text-slate-400">Match ID: {matchId}</p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            className="pill text-xs text-slate-200"
            onClick={toggleMute}
            aria-pressed={muted}
            title={muted ? 'Unmute sound effects' : 'Mute sound effects'}
          >
            {muted ? '🔇 Sound off' : '🔊 Sound on'}
          </button>
          {status === 'InProgress' &&
            (confirmingResign ? (
              <span className="flex items-center gap-2 text-xs">
                <span className="text-slate-300">Resign this match?</span>
                <button type="button" className="game-btn game-btn-resign px-3 py-1" onClick={confirmResign}>
                  Yes, resign
                </button>
                <button
                  type="button"
                  className="game-btn bg-slate-700 px-3 py-1"
                  onClick={() => setConfirmingResign(false)}
                >
                  Cancel
                </button>
              </span>
            ) : (
              <button
                type="button"
                className="game-btn game-btn-resign px-3 py-1 text-xs"
                onClick={() => setConfirmingResign(true)}
                disabled={!connected}
              >
                Resign
              </button>
            ))}
          <div className={`pill text-xs text-slate-300 ${connected ? 'glow pulse' : ''}`}>
            {connected ? 'Live' : 'Connecting...'}
          </div>
        </div>
      </div>

      {lastError && (
        <div className="error-toast rounded-lg bg-rose-600/20 border border-rose-500 p-3 text-rose-200 text-sm" role="alert">
          <span>{lastError}</span>
          <button type="button" className="error-toast-close" onClick={clearError} aria-label="Dismiss error">
            ×
          </button>
        </div>
      )}

      {showTonj && (
        <div
          className="tonj-overlay rounded-lg border border-amber-500 bg-amber-500/20 p-4 text-center text-2xl font-bold"
          role="status"
        >
          TONJ!
        </div>
      )}

      {showEndModal && matchState && (
        <GameEndModal
          winner={matchState.winner}
          myIndex={myIndex}
          lastEvent={matchState.last_event}
          onClose={closeEndModal}
          onBackToLobby={() => navigate('/')}
        />
      )}

      {matchState?.status === 'WaitingForPlayers' ? (
        <WaitingForOpponent inviteCode={matchState.invite_code} />
      ) : matchState ? (
        <GameBoard
          state={matchState}
          myIndex={myIndex}
          connected={connected}
          onMove={sendMove}
          animationTriggerRef={animationTriggerRef}
        />
      ) : (
        <div className="rounded-xl table p-8 text-center text-slate-300">
          {connected ? 'Waiting for match state...' : 'Connecting...'}
        </div>
      )}

      {isFinished && !showEndModal && (
        <div className="flex justify-center">
          <button type="button" className="game-btn bg-emerald-600 px-4 py-2" onClick={() => navigate('/')}>
            Back to Lobby
          </button>
        </div>
      )}

      {showDebug && <EventsLog events={events} />}
    </section>
  );
}
