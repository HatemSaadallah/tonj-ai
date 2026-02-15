import { useEffect, useRef, useState } from 'react';
import { useParams } from 'react-router-dom';
import { useMatchSocket } from '../useMatchSocket';

export function Match() {
  const { id } = useParams<{ id: string }>();
  const matchId = id || null;
  const { matchState, events, connected, tonjTrigger, send } = useMatchSocket(matchId);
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

      <div className="rounded-xl table p-4 space-y-4">
        <p className="text-sm text-slate-300">Match state (live)</p>
        <pre className="text-xs text-slate-200 card p-3 overflow-auto max-h-64">
          {matchState
            ? JSON.stringify(matchState, null, 2)
            : 'Waiting for match state...'}
        </pre>
      </div>

      <div className="rounded-lg panel p-4">
        <h2 className="text-lg font-semibold">Actions</h2>
        <div className="flex flex-wrap gap-2 mt-2">
          <button
            onClick={() => send('play_move', 'Draw')}
            className="rounded bg-slate-700 px-3 py-2 text-xs font-semibold"
          >
            Draw
          </button>
          <button
            onClick={() => send('resign', null)}
            className="rounded bg-rose-600 px-3 py-2 text-xs font-semibold"
          >
            Resign
          </button>
        </div>
        <p className="mt-2 text-xs text-slate-400">
          UI controls are basic; moves can be expanded to clickable legal actions.
        </p>
      </div>

      <div className="rounded-lg panel p-4">
        <h2 className="text-lg font-semibold">Events</h2>
        <pre
          ref={eventsRef}
          className="text-xs text-slate-300 mt-2 overflow-auto max-h-48"
        >
          {events.join('\n') || ''}
        </pre>
      </div>
    </section>
  );
}
