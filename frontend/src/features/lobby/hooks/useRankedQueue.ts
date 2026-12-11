import { useCallback, useEffect, useRef, useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { errorMessage, getMatchmakingStatus, joinMatchmaking, leaveMatchmaking } from '@/services/api';
import type { MatchmakingResponse } from '@/services/api';

const POLL_INTERVAL_MS = 1500;

/** A live ranked search, as last reported by the server. */
export interface RankedSearch {
  elo: number;
  searchRange: number;
  queueSize: number;
  /** Local clock (ms) when the search started, so the wait timer can tick between polls. */
  startedAtMs: number;
}

export interface RankedQueue {
  search: RankedSearch | null;
  joining: boolean;
  error: string | null;
  clearError: () => void;
  findMatch: () => Promise<void>;
  cancel: () => Promise<void>;
}

function leaveQuietly(): void {
  // Nothing on screen can react any more; the server also drops stale queue entries.
  leaveMatchmaking().catch((err: unknown) => console.warn('Leaving the ranked queue failed', err));
}

/**
 * Join, poll and leave the ranked matchmaking queue. Navigates to the match as soon as the
 * server pairs us, and leaves the queue if the page unmounts or closes mid-search.
 */
export function useRankedQueue(): RankedQueue {
  const navigate = useNavigate();
  const [search, setSearch] = useState<RankedSearch | null>(null);
  const [joining, setJoining] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const queuedRef = useRef(false);
  const unmountedRef = useRef(false);

  const applyResponse = useCallback(
    (res: MatchmakingResponse) => {
      if (res.status === 'matched') {
        queuedRef.current = false;
        setSearch(null);
        navigate(`/match/${res.match_id}`);
        return;
      }
      if (res.status === 'idle') {
        const wasQueued = queuedRef.current;
        queuedRef.current = false;
        setSearch(null);
        if (wasQueued) setError('The ranked search ended. Try again.');
        return;
      }
      queuedRef.current = true;
      setSearch({
        elo: res.elo,
        searchRange: res.search_range,
        queueSize: res.queue_size,
        startedAtMs: Date.now() - res.wait_secs * 1000,
      });
    },
    [navigate],
  );

  const searching = search !== null;

  useEffect(() => {
    if (!searching) return;
    let cancelled = false;
    let timer: number | undefined;
    // Chained timeouts rather than an interval, so a slow response never overlaps the next poll.
    const poll = () => {
      getMatchmakingStatus().then(
        (res) => {
          if (cancelled) return;
          applyResponse(res);
          if (res.status === 'queued') timer = window.setTimeout(poll, POLL_INTERVAL_MS);
        },
        (err: unknown) => {
          if (cancelled) return;
          setError(errorMessage(err, 'Lost contact with the ranked queue'));
          timer = window.setTimeout(poll, POLL_INTERVAL_MS);
        },
      );
    };
    timer = window.setTimeout(poll, POLL_INTERVAL_MS);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [searching, applyResponse]);

  useEffect(() => {
    unmountedRef.current = false;
    const onPageHide = () => {
      if (queuedRef.current) leaveQuietly();
    };
    window.addEventListener('pagehide', onPageHide);
    return () => {
      window.removeEventListener('pagehide', onPageHide);
      unmountedRef.current = true;
      onPageHide();
    };
  }, []);

  const findMatch = useCallback(async () => {
    setError(null);
    setJoining(true);
    try {
      const res = await joinMatchmaking();
      if (unmountedRef.current) {
        // The player left the lobby while the join was in flight; don't strand them in the queue.
        if (res.status === 'queued') leaveQuietly();
        return;
      }
      applyResponse(res);
    } catch (err) {
      setError(errorMessage(err, 'Failed to join the ranked queue'));
    } finally {
      setJoining(false);
    }
  }, [applyResponse]);

  const cancel = useCallback(async () => {
    queuedRef.current = false;
    setSearch(null);
    try {
      await leaveMatchmaking();
    } catch (err) {
      setError(errorMessage(err, 'Failed to leave the ranked queue'));
    }
  }, []);

  const clearError = useCallback(() => setError(null), []);

  return { search, joining, error, clearError, findMatch, cancel };
}
