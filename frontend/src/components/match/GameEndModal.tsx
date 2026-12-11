import { useEffect } from 'react';
import type { GameEvent } from '../../game-types';

interface GameEndModalProps {
  winner: number | null;
  myIndex: number;
  lastEvent: GameEvent | null;
  onClose: () => void;
  onBackToLobby: () => void;
}

function headline(winner: number | null, iWon: boolean): string {
  if (winner === null) return 'Game over';
  return iWon ? 'Congratulations!' : 'Hard luck!';
}

function detail(winner: number | null, iWon: boolean, myIndex: number, lastEvent: GameEvent | null): string {
  if (lastEvent && 'Resigned' in lastEvent) {
    return lastEvent.Resigned.player === myIndex ? 'You resigned this match.' : 'Your opponent resigned. You win!';
  }
  if (winner === null) return 'The match has ended.';
  return iWon ? 'You won this round.' : "You didn't win this time.";
}

export function GameEndModal({ winner, myIndex, lastEvent, onClose, onBackToLobby }: GameEndModalProps) {
  const iWon = winner !== null && winner === myIndex;

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [onClose]);

  return (
    <div
      className="game-end-modal-backdrop"
      onClick={onClose}
      role="dialog"
      aria-modal="true"
      aria-labelledby="game-end-title"
    >
      <div
        className={`game-end-modal ${iWon ? 'game-end-win' : 'game-end-lose'}`}
        onClick={(e) => e.stopPropagation()}
      >
        <h2 id="game-end-title" className="text-2xl font-bold mb-2">
          {headline(winner, iWon)}
        </h2>
        <p className="text-slate-300 mb-4">{detail(winner, iWon, myIndex, lastEvent)}</p>
        <div className="flex gap-3 justify-center">
          <button type="button" className="game-btn bg-emerald-600 px-4 py-2" onClick={onBackToLobby} autoFocus>
            Back to Lobby
          </button>
          <button type="button" className="game-btn bg-slate-700 px-4 py-2" onClick={onClose}>
            View Board
          </button>
        </div>
      </div>
    </div>
  );
}
