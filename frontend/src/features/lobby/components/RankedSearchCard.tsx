import { useEffect, useState } from 'react';
import type { RankedSearch } from '@/features/lobby/hooks/useRankedQueue';

interface RankedSearchCardProps {
  search: RankedSearch;
  onCancel: () => void;
}

/** "12s" under a minute, "1:05" after. */
function formatWait(totalSecs: number): string {
  if (totalSecs < 60) return `${totalSecs}s`;
  const minutes = Math.floor(totalSecs / 60);
  const seconds = String(totalSecs % 60).padStart(2, '0');
  return `${minutes}:${seconds}`;
}

/** The live "searching for an opponent" card shown while the player sits in the ranked queue. */
export function RankedSearchCard({ search, onCancel }: RankedSearchCardProps) {
  const [nowMs, setNowMs] = useState(() => Date.now());

  useEffect(() => {
    const id = window.setInterval(() => setNowMs(Date.now()), 1000);
    return () => window.clearInterval(id);
  }, []);

  const waitSecs = Math.max(0, Math.floor((nowMs - search.startedAtMs) / 1000));
  const others = Math.max(0, search.queueSize - 1);
  const queueLine =
    others === 0 ? 'You are first in the queue' : `${others} other ${others === 1 ? 'player' : 'players'} searching`;

  return (
    <div className="ranked-search">
      <div className="ranked-radar" aria-hidden="true">
        <span className="ranked-radar-ring" />
        <span className="ranked-radar-ring ranked-radar-ring-late" />
        <span className="ranked-radar-sweep" />
        <span className="ranked-radar-core">{search.elo}</span>
      </div>

      <div className="ranked-search-copy">
        <p className="ranked-search-title" role="status">
          Searching near <span className="elo-mono">{search.elo}</span> Elo (±{search.searchRange})…
        </p>
        <p className="ranked-search-meta">
          <span className="ranked-search-timer" role="timer" aria-label={`Searching for ${waitSecs} seconds`}>
            {formatWait(waitSecs)}
          </span>
          <span aria-hidden="true">·</span>
          <span>{queueLine}</span>
        </p>
      </div>

      <button type="button" className="parlour-btn parlour-btn-ghost parlour-btn-full" onClick={onCancel}>
        Cancel Search
      </button>
    </div>
  );
}
