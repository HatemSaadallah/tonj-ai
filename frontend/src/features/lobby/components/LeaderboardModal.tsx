import { useEffect, useState } from 'react';
import { errorMessage, getLeaderboard } from '@/services/api';
import type { LeaderboardEntry, LeaderboardResponse } from '@/services/api';
import { classNames } from '@/shared/utils/classNames';

export interface LeaderboardModalProps {
  open: boolean;
  onClose: () => void;
}

type LoadState =
  | { phase: 'loading' }
  | { phase: 'error'; message: string }
  | { phase: 'ready'; board: LeaderboardResponse };

const MEDAL_CLASSES: Record<number, string> = {
  1: 'leaderboard-rank-gold',
  2: 'leaderboard-rank-silver',
  3: 'leaderboard-rank-bronze',
};

function LeaderboardRow({ entry }: { entry: LeaderboardEntry }) {
  return (
    <tr className={classNames('leaderboard-row', entry.is_me && 'leaderboard-row-me')} aria-current={entry.is_me || undefined}>
      <td>
        <span className={classNames('leaderboard-rank', MEDAL_CLASSES[entry.rank])}>#{entry.rank}</span>
      </td>
      <td className="leaderboard-name-cell">
        <span className="leaderboard-name" title={entry.display_name}>
          {entry.display_name}
        </span>
        {entry.is_me && <span className="leaderboard-you">You</span>}
      </td>
      <td className="leaderboard-col-tier">
        <span className="rank-tier-pill">{entry.rank_tier}</span>
      </td>
      <td className="leaderboard-record">
        <span className="leaderboard-wins">{entry.wins}</span>–<span className="leaderboard-losses">{entry.losses}</span>
      </td>
      <td className="leaderboard-elo elo-mono">{entry.elo}</td>
    </tr>
  );
}

function LeaderboardTable({ board }: { board: LeaderboardResponse }) {
  if (board.entries.length === 0) {
    return (
      <div className="leaderboard-empty">
        <p className="leaderboard-empty-title">No ranked games played yet.</p>
        <p className="leaderboard-empty-sub">Win the first ranked match to claim the #1 seat in the parlour.</p>
      </div>
    );
  }
  const meOutsideTop =
    board.me !== null && board.me.rank !== null && !board.entries.some((entry) => entry.is_me);
  const myEntry: LeaderboardEntry | null =
    meOutsideTop && board.me && board.me.rank !== null
      ? { ...board.me, rank: board.me.rank, is_me: true }
      : null;
  return (
    <table className="leaderboard-table">
      <caption className="sr-only">Top ranked Tonj players</caption>
      <thead>
        <tr>
          <th scope="col">Rank</th>
          <th scope="col">Player</th>
          <th scope="col" className="leaderboard-col-tier">
            Tier
          </th>
          <th scope="col">W–L</th>
          <th scope="col" className="leaderboard-elo">
            Elo
          </th>
        </tr>
      </thead>
      <tbody>
        {board.entries.map((entry, idx) => (
          <LeaderboardRow key={`${entry.rank}-${entry.display_name}-${idx}`} entry={entry} />
        ))}
      </tbody>
      {myEntry && (
        <tbody className="leaderboard-my-standing">
          <tr className="leaderboard-gap" aria-hidden="true">
            <td colSpan={5}>Your standing</td>
          </tr>
          <LeaderboardRow entry={myEntry} />
        </tbody>
      )}
    </table>
  );
}

function LeaderboardDialog({ onClose }: { onClose: () => void }) {
  const [load, setLoad] = useState<LoadState>({ phase: 'loading' });

  useEffect(() => {
    let cancelled = false;
    getLeaderboard().then(
      (board) => {
        if (!cancelled) setLoad({ phase: 'ready', board });
      },
      (err: unknown) => {
        if (!cancelled) setLoad({ phase: 'error', message: errorMessage(err, 'Failed to load the leaderboard') });
      },
    );
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [onClose]);

  return (
    <div
      className="rules-modal-backdrop"
      onClick={onClose}
      role="dialog"
      aria-modal="true"
      aria-labelledby="leaderboard-title"
    >
      <div className="rules-modal leaderboard-modal" onClick={(e) => e.stopPropagation()}>
        <header className="rules-header">
          <div className="rules-header-left">
            <div className="rules-emblem" aria-hidden="true">
              <svg width="20" height="20" viewBox="0 0 24 24" fill="none">
                <path d="M7 4H17V9C17 11.8 14.8 14 12 14C9.2 14 7 11.8 7 9V4Z" stroke="currentColor" strokeWidth="1.6" />
                <path
                  d="M7 6H4.5C4.5 8.5 5.6 10 7.4 10.4M17 6H19.5C19.5 8.5 18.4 10 16.6 10.4M12 14V17.5M8.5 20H15.5L14.8 17.5H9.2L8.5 20Z"
                  stroke="currentColor"
                  strokeWidth="1.6"
                  strokeLinejoin="round"
                />
              </svg>
            </div>
            <div>
              <h2 id="leaderboard-title" className="rules-title">
                Parlour Leaderboard
              </h2>
              <p className="rules-subtitle">Top ranked Tonj players</p>
            </div>
          </div>
          <button type="button" className="rules-close-btn" onClick={onClose} aria-label="Close leaderboard" autoFocus>
            ×
          </button>
        </header>

        <div className="rules-body leaderboard-body" aria-busy={load.phase === 'loading'}>
          {load.phase === 'loading' && <p className="leaderboard-status">Tallying the standings…</p>}
          {load.phase === 'error' && (
            <p className="leaderboard-status leaderboard-status-error" role="alert">
              {load.message}
            </p>
          )}
          {load.phase === 'ready' && <LeaderboardTable board={load.board} />}
        </div>
      </div>
    </div>
  );
}

/** Ranked standings dialog; closes on Escape, the × button or a backdrop click. */
export function LeaderboardModal({ open, onClose }: LeaderboardModalProps) {
  // Mounting the dialog fresh on each open refetches the standings and resets the loading state.
  if (!open) return null;
  return <LeaderboardDialog onClose={onClose} />;
}
