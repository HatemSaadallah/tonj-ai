import { useCallback, useEffect, useRef, useState } from 'react';
import { useParams } from 'react-router-dom';
import { useMatchSocket } from '../useMatchSocket';
import { GameBoard } from '../components/GameBoard';
import { isGameState } from '../game-types';
import type { Card as CardType } from '../game-types';
import { canFlipWaste } from '../legal-moves';
import { moveFlipWasteIntoHand } from '../moves';

function eventToZone(lastEvent: Record<string, unknown>, player: number): string | null {
  if (lastEvent.CardPlayed && typeof lastEvent.CardPlayed === 'object') {
    const cp = lastEvent.CardPlayed as Record<string, unknown>;
    const target = cp.target;
    if (target && typeof target === 'object') {
      const t = target as Record<string, { index?: number; player?: number }>;
      if ('Foundation' in t) return `foundation:${t.Foundation?.index ?? 0}`;
      if ('House' in t) return `house:${t.House?.index ?? 0}`;
      if ('OpponentReserve' in t) return `opponentReserve:${t.OpponentReserve?.player ?? 0}`;
      if ('OpponentWaste' in t) return `opponentWaste:${t.OpponentWaste?.player ?? 0}`;
    }
  }
  if (lastEvent.Discarded && typeof lastEvent.Discarded === 'object') {
    const d = lastEvent.Discarded as Record<string, unknown>;
    const p = typeof d.player === 'number' ? d.player : player;
    return `waste-${p}`;
  }
  return null;
}

export function Match() {
  const { id } = useParams<{ id: string }>();
  const matchId = id || null;
  const animationTriggerRef = useRef<((card: CardType, toZone: string) => void) | null>(null);
  const onBeforeStateUpdate = useCallback(
    (_prev: unknown, next: unknown, guestIdVal: string | null) => {
      const n = next as { last_event?: unknown; players?: { id: string }[] };
      const le = n?.last_event;
      if (!le || typeof le !== 'object') return;
      const ev = le as Record<string, unknown>;
      const myIndex = n.players?.findIndex((p: { id: string }) => p.id === guestIdVal) ?? 0;
      if (myIndex < 0) return;
      let player = 0;
      let card: CardType | null = null;
      if (ev.CardPlayed && typeof ev.CardPlayed === 'object') {
        const cp = ev.CardPlayed as Record<string, unknown>;
        player = (cp.player as number) ?? 0;
        card = (cp.card as CardType) ?? null;
      } else if (ev.Discarded && typeof ev.Discarded === 'object') {
        const d = ev.Discarded as Record<string, unknown>;
        player = (d.player as number) ?? 0;
        card = (d.card as CardType) ?? null;
      }
      if (!card || player === myIndex) return;
      const toZone = eventToZone(ev, player);
      if (toZone) animationTriggerRef?.current?.(card, toZone);
    },
    [],
  );
  const { matchState, guestId, events, connected, tonjTrigger, send } = useMatchSocket(matchId, {
    onBeforeStateUpdate,
  });
  const [showTonj, setShowTonj] = useState(false);
  const eventsRef = useRef<HTMLPreElement>(null);
  const prevEventsLen = useRef(0);

  useEffect(() => {
    if (events.length > prevEventsLen.current) {
      const el = eventsRef.current;
      if (el) el.scrollTop = el.scrollHeight;
    }
    prevEventsLen.current = events.length;
  }, [events]);

  useEffect(() => {
    if (tonjTrigger > 0) {
      setShowTonj(true);
      const t = setTimeout(() => setShowTonj(false), 1400);
      return () => clearTimeout(t);
    }
  }, [tonjTrigger]);

  const myIndex =
    isGameState(matchState) && guestId
      ? matchState.players.findIndex((p) => p.id === guestId)
      : 0;
  const validIndex = myIndex >= 0 ? myIndex : 0;

  const [showGameEndModal, setShowGameEndModal] = useState(true);
  const gameEndResult = (() => {
    if (!isGameState(matchState) || matchState.status !== 'Finished') return null;
    const le = matchState.last_event as Record<string, unknown> | null;
    const ge = le?.GameEnd as { winner?: number } | undefined;
    const winner = typeof ge?.winner === 'number' ? ge.winner : null;
    if (winner == null) return null;
    return { winner, iWon: winner === validIndex };
  })();

  useEffect(() => {
    if (!gameEndResult || !showGameEndModal) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setShowGameEndModal(false);
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [gameEndResult, showGameEndModal]);

  const lastAutoFlipRef = useRef<string>('');

  useEffect(() => {
    if (!isGameState(matchState) || !connected) return;
    if (matchState.status !== 'InProgress') return;
    if (matchState.turn_player !== validIndex) return;
    if (!canFlipWaste(matchState, validIndex)) return;
    const p = matchState.players[validIndex];
    const key = `${matchState.turn_player}-${p?.hand?.length ?? 0}-${p?.waste?.length ?? 0}`;
    if (lastAutoFlipRef.current === key) return;
    lastAutoFlipRef.current = key;
    send('play_move', moveFlipWasteIntoHand());
  }, [matchState, connected, validIndex, send]);

  const handleMove = (payload: unknown) => {
    send('play_move', payload);
  };

  if (!matchId) {
    return (
      <section>
        <p className="text-slate-300">No match ID</p>
      </section>
    );
  }

  return (
    <section className="space-y-4">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-2xl font-bold">Match</h1>
          <p className="text-sm text-slate-300">Match ID: {matchId}</p>
        </div>
        <div
          className={`pill text-xs text-slate-300 ${connected ? 'glow pulse' : ''}`}
        >
          {connected ? 'Live' : 'Connecting...'}
        </div>
      </div>

      <div
        id="tonj-overlay"
        className="tonj-overlay rounded-lg border border-amber-500 bg-amber-500/20 p-4 text-center text-2xl font-bold"
        style={{ display: showTonj ? 'block' : 'none' }}
      >
        TONJ!
      </div>

      {gameEndResult && showGameEndModal && (
        <div
          className="game-end-modal-backdrop"
          onClick={() => setShowGameEndModal(false)}
          role="dialog"
          aria-modal="true"
          aria-labelledby="game-end-title"
        >
          <div
            className={`game-end-modal ${gameEndResult.iWon ? 'game-end-win' : 'game-end-lose'}`}
            onClick={(e) => e.stopPropagation()}
          >
            <h2 id="game-end-title" className="text-2xl font-bold mb-2">
              {gameEndResult.iWon ? 'Congratulations!' : 'Hard luck!'}
            </h2>
            <p className="text-slate-300 mb-4">
              {gameEndResult.iWon ? 'You won this round.' : "You didn't win this time."}
            </p>
            <button
              type="button"
              className="game-btn bg-sky-600 px-4 py-2 rounded-lg"
              onClick={() => setShowGameEndModal(false)}
            >
              Close
            </button>
          </div>
        </div>
      )}

      {isGameState(matchState) ? (
        <GameBoard
          state={matchState}
          myIndex={validIndex}
          connected={connected}
          onMove={handleMove}
          animationTriggerRef={animationTriggerRef}
        />
      ) : (
        <div className="rounded-xl table p-8 text-center text-slate-300">
          {connected ? 'Waiting for match state...' : 'Connecting...'}
        </div>
      )}

      <details className="rounded-lg panel p-4">
        <summary className="text-sm text-slate-400 cursor-pointer">Events log</summary>
        <label className="flex items-center gap-2 mt-2 text-xs text-slate-400 cursor-pointer">
          <input
            type="checkbox"
            defaultChecked={typeof sessionStorage !== 'undefined' && sessionStorage.getItem('tonj_log_state') === '1'}
            onChange={(e) => {
              if (e.target.checked) sessionStorage.setItem('tonj_log_state', '1');
              else sessionStorage.removeItem('tonj_log_state');
            }}
          />
          Debug state (logs card movements & reverts to console)
        </label>
        <pre
          ref={eventsRef}
          className="text-xs text-slate-300 mt-2 overflow-auto max-h-32"
        >
          {events.join('\n') || '(no events yet)'}
        </pre>
      </details>
    </section>
  );
}
