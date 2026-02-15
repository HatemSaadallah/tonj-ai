import { useState, useEffect } from 'react';
import type { GameState } from '../../game-types';
import { playTimerTick } from '../../sounds';

const TURN_TIME = 20;

/**
 * Countdown timer driven by the backend-supplied deadline.
 * Returns the seconds remaining.
 */
export function useTurnTimer(state: GameState): number {
  const [timeLeft, setTimeLeft] = useState(TURN_TIME);

  useEffect(() => {
    if (state.status !== 'InProgress' || !state.turn_deadline_ms) return;
    const deadline = state.turn_deadline_ms;
    const tick = () => {
      const remaining = Math.max(0, Math.ceil((deadline - Date.now()) / 1000));
      setTimeLeft(remaining);
    };
    tick();
    const interval = setInterval(tick, 250);
    return () => clearInterval(interval);
  }, [state.turn_deadline_ms, state.status]);

  // Play a warning tick sound in the last 5 seconds
  useEffect(() => {
    if (timeLeft > 0 && timeLeft <= 5 && state.status === 'InProgress') {
      playTimerTick();
    }
  }, [timeLeft, state.status]);

  return timeLeft;
}
