import { useEffect, useRef, useState } from 'react';
import { useParams } from 'react-router-dom';
import { useMatchSocket } from '../useMatchSocket';
import { GameBoard } from '../components/GameBoard';
import { isGameState } from '../game-types';

export function Match() {
  const { id } = useParams<{ id: string }>();
  const matchId = id || null;
  const { matchState, guestId, events, connected, tonjTrigger, send } = useMatchSocket(matchId);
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

  const handleMove = (payload: unknown) => {
    send('play_move', payload);
  };

  const handleResign = () => {
    send('resign', null);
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

      {isGameState(matchState) ? (
        <GameBoard
          state={matchState}
          myIndex={validIndex}
          connected={connected}
          onMove={handleMove}
          onResign={handleResign}
        />
      ) : (
        <div className="rounded-xl table p-8 text-center text-slate-300">
          {connected ? 'Waiting for match state...' : 'Connecting...'}
        </div>
      )}

      <details className="rounded-lg panel p-4">
        <summary className="text-sm text-slate-400 cursor-pointer">Events log</summary>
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
