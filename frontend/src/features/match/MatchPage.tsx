import { useCallback, useEffect, useRef, useState } from 'react';
import { Link, useNavigate, useParams } from 'react-router-dom';
import { createMatch, errorMessage, isAiDifficulty } from '@/services/api';
import type { AiDifficulty } from '@/services/api';
import { GameBoard } from '@/features/match/board/GameBoard';
import type { AnimateOnly } from '@/features/match/board/types';
import { domZoneForTarget } from '@/features/match/board/moveHelpers';
import { RulesModal } from '@/shared/components/RulesModal';
import { ThemePicker } from '@/shared/components/ThemePicker';
import { EventsLog } from '@/features/match/components/EventsLog';
import { GameEndModal } from '@/features/match/components/GameEndModal';
import { MatchChat } from '@/features/match/components/MatchChat';
import { ReactionOverlay } from '@/features/match/components/ReactionOverlay';
import { WaitingForOpponent } from '@/features/match/components/WaitingForOpponent';
import type { Card as CardType, GameEvent, ViewerGameState } from '@/engine/types';
import { canFlipWaste } from '@/engine/legalMoves';
import { moveFlipWasteIntoHand } from '@/engine/moves';
import { isMuted, playGameOver, setMuted } from '@/services/sounds';
import { isDebugLoggingEnabled } from '@/engine/stateDiff';
import { capitalize } from '@/shared/utils/text';
import { useMatchSocket } from '@/features/match/hooks/useMatchSocket';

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

/** The server stores the AI difficulty name as the match's `ai_profile`. */
function difficultyFromProfile(profile: string | null): AiDifficulty {
  return isAiDifficulty(profile) ? profile : 'medium';
}

function formatModeBadge(state: ViewerGameState): string {
  if (state.mode === 'pvp') return 'PvP Table';
  const raw = state.ai_profile?.trim();
  return raw ? `vs AI · ${capitalize(raw)}` : 'vs AI';
}

function SpeakerOnIcon() {
  return (
    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" aria-hidden="true">
      <path
        d="M11 5L6.5 9H3.5V15H6.5L11 19V5Z"
        stroke="currentColor"
        strokeWidth="1.8"
        strokeLinejoin="round"
      />
      <path
        d="M15.2 8.8C16.8 10.4 16.8 13.6 15.2 15.2M18.2 6C21.2 9 21.2 15 18.2 18"
        stroke="currentColor"
        strokeWidth="1.8"
        strokeLinecap="round"
      />
    </svg>
  );
}

function SpeakerMutedIcon() {
  return (
    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" aria-hidden="true">
      <path
        d="M11 5L6.5 9H3.5V15H6.5L11 19V5Z"
        stroke="currentColor"
        strokeWidth="1.8"
        strokeLinejoin="round"
      />
      <path
        d="M16 9.5L21 14.5M21 9.5L16 14.5"
        stroke="currentColor"
        strokeWidth="1.8"
        strokeLinecap="round"
      />
    </svg>
  );
}

function BackArrowIcon() {
  return (
    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" aria-hidden="true">
      <path
        d="M15 6L9 12L15 18"
        stroke="currentColor"
        strokeWidth="2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

export function MatchPage() {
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
  const {
    matchState,
    events,
    connected,
    lastError,
    clearError,
    sendMove,
    resign,
    chatMessages,
    activeReactions,
    sendChat,
    sendReaction,
  } = useMatchSocket(matchId, { onBeforeStateUpdate });

  const myIndex = matchState?.viewer_index ?? 0;
  const status = matchState?.status ?? null;
  const isPvp = matchState?.mode === 'pvp';
  const opponentName = matchState?.players[1 - myIndex]?.name ?? 'Opponent';

  const [actionError, setActionError] = useState<string | null>(null);
  const [confirmingResign, setConfirmingResign] = useState(false);
  const [rulesOpen, setRulesOpen] = useState(false);
  const [restarting, setRestarting] = useState(false);

  // Reset per-match UI controls cleanly when navigating to a new match ID.
  const [trackedMatchId, setTrackedMatchId] = useState(matchId);
  if (trackedMatchId !== matchId) {
    setTrackedMatchId(matchId);
    setConfirmingResign(false);
    setActionError(null);
    setRestarting(false);
  }

  useEffect(() => {
    if (!lastError) return;
    const timer = setTimeout(clearError, ERROR_TOAST_MS);
    return () => clearTimeout(timer);
  }, [lastError, clearError]);

  useEffect(() => {
    if (!actionError) return;
    const timer = setTimeout(() => setActionError(null), ERROR_TOAST_MS);
    return () => clearTimeout(timer);
  }, [actionError]);

  const [muted, setMutedState] = useState(isMuted);
  const toggleMute = () => {
    const next = !muted;
    setMuted(next);
    setMutedState(next);
  };

  const confirmResign = () => {
    resign();
    setConfirmingResign(false);
  };

  const isFinished = status === 'Finished';
  const [dismissedEndFor, setDismissedEndFor] = useState<string | null>(null);
  const showEndModal = isFinished && dismissedEndFor !== matchId;
  const closeEndModal = useCallback(() => setDismissedEndFor(matchId), [matchId]);

  const winner = matchState?.winner ?? null;
  const iWon = winner !== null && winner === myIndex;

  const gameOverPlayedFor = useRef<string | null>(null);
  useEffect(() => {
    if (!isFinished || !matchId || gameOverPlayedFor.current === matchId) return;
    gameOverPlayedFor.current = matchId;
    playGameOver(iWon);
  }, [isFinished, matchId, iWon]);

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

  const handlePlayAgain = useCallback(async () => {
    if (!matchState || restarting) return;
    setRestarting(true);
    setActionError(null);
    try {
      const difficulty = matchState.mode === 'pvai' ? difficultyFromProfile(matchState.ai_profile) : undefined;
      const next = await createMatch(matchState.mode, difficulty);
      setDismissedEndFor(null);
      navigate(`/match/${next.id}`);
    } catch (err) {
      setActionError(errorMessage(err, 'Failed to start a new match'));
    } finally {
      setRestarting(false);
    }
  }, [matchState, restarting, navigate]);

  const [showDebug] = useState(() => import.meta.env.DEV || isDebugLoggingEnabled());

  if (!matchId) {
    return (
      <div className="match-shell">
        <main className="match-stage">
          <div className="match-loading-panel">
            <h1 className="match-loading-title">Table Not Found</h1>
            <p className="match-loading-sub">No match ID was provided in the address.</p>
            <Link to="/" className="parlour-btn parlour-btn-brass">
              Return to Lobby
            </Link>
          </div>
        </main>
      </div>
    );
  }

  const activeError = lastError ?? actionError;
  const dismissActiveError = () => {
    if (lastError) clearError();
    if (actionError) setActionError(null);
  };

  return (
    <div className="match-shell">
      <header className="match-hud">
        <div className="match-hud-left">
          <Link to="/" className="hud-pill" aria-label="Back to Lobby">
            <BackArrowIcon />
            <span>Lobby</span>
          </Link>

          {matchState && <span className="hud-mode-badge">{formatModeBadge(matchState)}</span>}

          <span
            className={`hud-status ${connected ? 'hud-status-live' : 'hud-status-reconnecting'}`}
            role="status"
          >
            <span className="hud-status-dot" aria-hidden="true" />
            <span>{connected ? 'Live' : 'Reconnecting…'}</span>
          </span>
        </div>

        <div className="match-hud-right">
          {isPvp && (
            <MatchChat
              messages={chatMessages}
              myIndex={myIndex}
              opponentName={opponentName}
              connected={connected}
              onSend={sendChat}
            />
          )}

          <ThemePicker variant="hud" />

          <button
            type="button"
            className="hud-pill"
            onClick={toggleMute}
            aria-pressed={muted}
            aria-label={muted ? 'Unmute sound effects' : 'Mute sound effects'}
            title={muted ? 'Unmute sound effects' : 'Mute sound effects'}
          >
            {muted ? <SpeakerMutedIcon /> : <SpeakerOnIcon />}
            <span className="hud-btn-label">{muted ? 'Muted' : 'Sound'}</span>
          </button>

          <button
            type="button"
            className="hud-pill hud-pill-accent"
            onClick={() => setRulesOpen(true)}
            aria-label="Open Tonj rules"
            title="How to Play"
          >
            <span aria-hidden="true">?</span>
            <span className="hud-btn-label">Rules</span>
          </button>

          {status === 'InProgress' &&
            (confirmingResign ? (
              <span className="hud-resign-confirm">
                <span>Resign?</span>
                <button
                  type="button"
                  className="hud-pill hud-pill-danger-solid"
                  onClick={confirmResign}
                >
                  Yes
                </button>
                <button
                  type="button"
                  className="hud-pill"
                  onClick={() => setConfirmingResign(false)}
                >
                  Cancel
                </button>
              </span>
            ) : (
              <button
                type="button"
                className="hud-pill hud-pill-danger"
                onClick={() => setConfirmingResign(true)}
                disabled={!connected}
              >
                Resign
              </button>
            ))}

          {isFinished && !showEndModal && (
            <>
              <button
                type="button"
                className="hud-pill hud-pill-accent"
                onClick={() => setDismissedEndFor(null)}
              >
                Summary
              </button>
              <button
                type="button"
                className="hud-pill hud-pill-emerald"
                onClick={() => void handlePlayAgain()}
                disabled={restarting}
              >
                {restarting ? 'Dealing…' : 'Play Again'}
              </button>
            </>
          )}
        </div>
      </header>

      {activeError && (
        <div className="match-error-toast" role="alert">
          <span>{activeError}</span>
          <button
            type="button"
            className="parlour-alert-close"
            onClick={dismissActiveError}
            aria-label="Dismiss error"
          >
            ×
          </button>
        </div>
      )}

      <main className="match-stage">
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
          <div className="match-loading-panel" role="status" aria-live="polite">
            <div className="waiting-emblem" aria-hidden="true">
              <span className="waiting-ring-outer" />
              <span className="waiting-ring-inner" />
              <span className="waiting-emblem-core">
                <svg width="15" height="15" viewBox="0 0 24 24" fill="none">
                  <path d="M12 3L20 12L12 21L4 12L12 3Z" stroke="currentColor" strokeWidth="1.8" />
                </svg>
              </span>
            </div>
            <h1 className="match-loading-title">Preparing the Table…</h1>
            <p className="match-loading-sub">
              {connected ? 'Dealing the cards onto the felt…' : 'Connecting to the parlour…'}
            </p>
          </div>
        )}
      </main>

      {isPvp && matchState?.status !== 'WaitingForPlayers' && (
        <ReactionOverlay
          reactions={activeReactions}
          myIndex={myIndex}
          connected={connected}
          onReact={sendReaction}
        />
      )}

      {showEndModal && matchState && (
        <GameEndModal
          state={matchState}
          restarting={restarting}
          onPlayAgain={() => void handlePlayAgain()}
          onClose={closeEndModal}
          onBackToLobby={() => navigate('/')}
        />
      )}

      <RulesModal open={rulesOpen} onClose={() => setRulesOpen(false)} />

      {showDebug && <EventsLog events={events} />}
    </div>
  );
}
