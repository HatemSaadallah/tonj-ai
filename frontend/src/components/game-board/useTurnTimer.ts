import { useState, useEffect } from 'react';
import type { ViewerGameState } from '../../game-types';
import { playTimerTick } from '../../sounds';

const TURN_TIME_SECS = 20;
const WARNING_SECS = 5;
const TICK_MS = 250;

interface Countdown {
  /** The deadline this countdown belongs to, so a stale value from the last turn is never used. */
  deadline: number;
  secondsLeft: number;
}

/**
 * Countdown driven by the server's turn deadline. The deadline is in server time, so the
 * client clock is corrected by the offset between `server_now_ms` and the local clock.
 * Returns the seconds remaining.
 */
export function useTurnTimer(state: ViewerGameState, myIndex: number): number {
  const [countdown, setCountdown] = useState<Countdown | null>(null);
  const deadline = state.status === 'InProgress' ? state.turn_deadline_ms : null;
  const serverNow = state.server_now_ms;
  const isMyTurn = state.status === 'InProgress' && state.turn_player === myIndex;

  useEffect(() => {
    if (deadline === null) return;
    // Measured when this state arrives; network latency makes it a slight underestimate, which is safe.
    const offsetMs = serverNow - Date.now();
    const tick = () => {
      const remainingMs = deadline - (Date.now() + offsetMs);
      const secondsLeft = Math.max(0, Math.ceil(remainingMs / 1000));
      setCountdown((prev) =>
        prev?.deadline === deadline && prev.secondsLeft === secondsLeft ? prev : { deadline, secondsLeft },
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
  const secondsLeft = current?.secondsLeft ?? null;

  // Warn the viewer only on their own turn; the opponent's (or AI's) clock stays silent.
  useEffect(() => {
    if (!isMyTurn || secondsLeft === null) return;
    if (secondsLeft > 0 && secondsLeft <= WARNING_SECS) {
      playTimerTick();
    }
  }, [secondsLeft, isMyTurn]);

  return secondsLeft ?? TURN_TIME_SECS;
}
