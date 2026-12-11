import { useState, useEffect } from 'react';
import type { ViewerGameState } from '@/engine/types';
import { playTimerTick } from '@/services/sounds';

const TURN_TIME_SECS = 20;
const TURN_TIME_MS = TURN_TIME_SECS * 1000;
const WARNING_SECS = 5;
/** Fast enough for the countdown ring to sweep smoothly; the CSS transition fills the gaps. */
const TICK_MS = 100;

interface Countdown {
  /** The deadline this countdown belongs to, so a stale value from the last turn is never used. */
  deadline: number;
  remainingMs: number;
}

export interface TurnTimer {
  /** Whole seconds left, rounded up (what the numeral shows). */
  secondsLeft: number;
  /** Fraction of the turn remaining, in [0, 1]. */
  progress: number;
}

/**
 * Countdown driven by the server's turn deadline. The deadline is in server time, so the
 * client clock is corrected by the offset between `server_now_ms` and the local clock.
 */
export function useTurnTimer(state: ViewerGameState, myIndex: number): TurnTimer {
  const [countdown, setCountdown] = useState<Countdown | null>(null);
  const deadline = state.status === 'InProgress' ? state.turn_deadline_ms : null;
  const serverNow = state.server_now_ms;
  const isMyTurn = state.status === 'InProgress' && state.turn_player === myIndex;

  useEffect(() => {
    if (deadline === null) return;
    // Measured when this state arrives; network latency makes it a slight underestimate, which is safe.
    const offsetMs = serverNow - Date.now();
    const tick = () => {
      const remainingMs = Math.max(0, deadline - (Date.now() + offsetMs));
      setCountdown((prev) =>
        prev?.deadline === deadline && prev.remainingMs === remainingMs ? prev : { deadline, remainingMs },
      );
    };
    const first = setTimeout(tick, 0);
    const interval = setInterval(tick, TICK_MS);
    return () => {
      clearTimeout(first);
      clearInterval(interval);
    };
  }, [deadline, serverNow]);

  const current = countdown !== null && countdown.deadline === deadline ? countdown : null;
  const secondsLeft = current === null ? null : Math.ceil(current.remainingMs / 1000);

  // Warn the viewer only on their own turn; the opponent's (or AI's) clock stays silent.
  useEffect(() => {
    if (!isMyTurn || secondsLeft === null) return;
    if (secondsLeft > 0 && secondsLeft <= WARNING_SECS) {
      playTimerTick();
    }
  }, [secondsLeft, isMyTurn]);

  if (current === null) {
    return { secondsLeft: TURN_TIME_SECS, progress: 1 };
  }
  const progress = Math.max(0, Math.min(1, current.remainingMs / TURN_TIME_MS));
  return { secondsLeft: secondsLeft ?? TURN_TIME_SECS, progress };
}
