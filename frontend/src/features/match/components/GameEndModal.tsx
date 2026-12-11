import { useEffect } from 'react';
import type { CSSProperties } from 'react';
import { cardsRemaining } from '@/engine/types';
import type { GameEvent, ViewerGameState } from '@/engine/types';

interface GameEndModalProps {
  state: ViewerGameState;
  restarting?: boolean;
  onPlayAgain: () => void;
  onClose: () => void;
  onBackToLobby: () => void;
}

interface ConfettiSpec {
  left: string;
  color: string;
  delay: string;
  dur: string;
  drift: string;
  rot: string;
}

const CONFETTI_SHARDS: ConfettiSpec[] = [
  { left: '8%', color: 'var(--gold-300)', delay: '0s', dur: '3.2s', drift: '28px', rot: '380deg' },
  { left: '16%', color: 'rgb(var(--glow-rgb))', delay: '0.4s', dur: '3.7s', drift: '-22px', rot: '-420deg' },
  { left: '24%', color: 'var(--gold-100)', delay: '0.9s', dur: '3.4s', drift: '36px', rot: '460deg' },
  { left: '33%', color: 'var(--gold-400)', delay: '0.2s', dur: '4.1s', drift: '-30px', rot: '340deg' },
  { left: '42%', color: '#f59e0b', delay: '1.2s', dur: '3.3s', drift: '18px', rot: '-390deg' },
  { left: '51%', color: 'rgb(var(--glow-rgb))', delay: '0.5s', dur: '3.8s', drift: '-26px', rot: '410deg' },
  { left: '59%', color: 'var(--gold-200)', delay: '1.5s', dur: '3.5s', drift: '34px', rot: '-450deg' },
  { left: '67%', color: 'var(--gold-100)', delay: '0.1s', dur: '3.9s', drift: '-18px', rot: '360deg' },
  { left: '75%', color: 'var(--gold-400)', delay: '0.8s', dur: '3.1s', drift: '26px', rot: '-380deg' },
  { left: '82%', color: '#e11d48', delay: '1.1s', dur: '3.6s', drift: '-34px', rot: '440deg' },
  { left: '89%', color: 'rgb(var(--glow-rgb))', delay: '0.3s', dur: '4.0s', drift: '20px', rot: '-410deg' },
  { left: '94%', color: 'var(--gold-300)', delay: '1.4s', dur: '3.4s', drift: '-24px', rot: '400deg' },
];

function headline(winner: number | null, iWon: boolean): string {
  if (winner === null) return 'Match Complete';
  return iWon ? 'Victory!' : 'Well Played';
}

function detail(winner: number | null, iWon: boolean, myIndex: number, lastEvent: GameEvent | null): string {
  if (lastEvent && 'Resigned' in lastEvent) {
    return lastEvent.Resigned.player === myIndex
      ? 'You resigned this match.'
      : 'Your opponent resigned — the table is yours!';
  }
  if (winner === null) return 'The match has ended.';
  return iWon
    ? 'You cleared your cards and commanded the felt.'
    : 'Your rival cleared their cards first. Ready for a rematch?';
}

/** "+18", "±0" or "−14" (a true minus sign, so it lines up with the plus). */
function formatDelta(delta: number): string {
  if (delta > 0) return `+${delta}`;
  if (delta < 0) return `\u2212${Math.abs(delta)}`;
  return '\u00b10';
}

function EloChangeBadge({ delta, newElo }: { delta: number; newElo: number }) {
  const tone = delta > 0 ? 'up' : delta < 0 ? 'down' : 'even';
  const spoken =
    delta === 0 ? `Rating unchanged at ${newElo}` : `Rating ${delta > 0 ? 'up' : 'down'} ${Math.abs(delta)} to ${newElo}`;
  return (
    <div className={`elo-delta elo-delta-${tone}`} role="status" aria-label={spoken}>
      <span className="elo-delta-change elo-mono">{formatDelta(delta)}</span>
      <span className="elo-delta-unit">Elo</span>
      <span className="elo-delta-arrow" aria-hidden="true">
        →
      </span>
      <span className="elo-delta-new elo-mono">{newElo}</span>
    </div>
  );
}

function VictoryCrest() {
  return (
    <svg width="32" height="32" viewBox="0 0 24 24" fill="none" aria-hidden="true">
      <path
        d="M3.5 17.5L5.5 8L10 11.8L12 5.8L14 11.8L18.5 8L20.5 17.5H3.5Z"
        stroke="currentColor"
        strokeWidth="1.7"
        strokeLinejoin="round"
        style={{ fill: 'rgba(var(--accent-hi-rgb), 0.2)' }}
      />
      <path d="M5 20.2H19" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
    </svg>
  );
}

function ShieldCrest() {
  return (
    <svg width="30" height="30" viewBox="0 0 24 24" fill="none" aria-hidden="true">
      <path
        d="M12 3L19 6.2V11.8C19 16.2 16 19.8 12 21.2C8 19.8 5 16.2 5 11.8V6.2L12 3Z"
        stroke="currentColor"
        strokeWidth="1.7"
        strokeLinejoin="round"
        fill="rgba(196, 190, 174, 0.1)"
      />
      <path d="M12 8.2L14.5 12L12 15.8L9.5 12L12 8.2Z" stroke="currentColor" strokeWidth="1.4" />
    </svg>
  );
}

export function GameEndModal({
  state,
  restarting = false,
  onPlayAgain,
  onClose,
  onBackToLobby,
}: GameEndModalProps) {
  const { winner, viewer_index: myIndex, last_event: lastEvent } = state;
  const iWon = winner !== null && winner === myIndex;

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [onClose]);

  const oppIndex = myIndex === 0 ? 1 : 0;
  const me = state.players[myIndex];
  const opp = state.players[oppIndex];
  const foundationsBuilt = state.foundations.reduce((sum, f) => sum + f.cards.length, 0);
  const myTotalLeft = cardsRemaining(me);
  const oppTotalLeft = cardsRemaining(opp);
  const myReserve = me?.reserve_count ?? 0;
  const oppReserve = opp?.reserve_count ?? 0;

  return (
    <div
      className="game-end-modal-backdrop"
      onClick={onClose}
      role="dialog"
      aria-modal="true"
      aria-labelledby="game-end-title"
    >
      {iWon && (
        <div className="confetti-layer" aria-hidden="true">
          {CONFETTI_SHARDS.map((shard, idx) => (
            <span
              key={idx}
              className="confetti-piece"
              style={
                {
                  left: shard.left,
                  backgroundColor: shard.color,
                  '--c-delay': shard.delay,
                  '--c-dur': shard.dur,
                  '--c-drift': shard.drift,
                  '--c-rot': shard.rot,
                } as CSSProperties
              }
            />
          ))}
        </div>
      )}

      <div
        className={`game-end-modal ${iWon ? 'game-end-win' : 'game-end-lose'}`}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="game-end-crest">{iWon ? <VictoryCrest /> : <ShieldCrest />}</div>

        <h2 id="game-end-title" className="game-end-title">
          {headline(winner, iWon)}
        </h2>
        <p className="game-end-detail">{detail(winner, iWon, myIndex, lastEvent)}</p>

        {state.elo_delta != null && state.new_elo != null && (
          <EloChangeBadge delta={state.elo_delta} newElo={state.new_elo} />
        )}

        <div className="game-end-stats" aria-label="Match statistics">
          <div className="stat-tile">
            <span className="stat-tile-value">
              {foundationsBuilt}
              <span className="stat-tile-unit"> / 104</span>
            </span>
            <span className="stat-tile-label">Foundations</span>
            <span className="stat-tile-sub">Built</span>
          </div>

          <div className="stat-tile">
            <span className="stat-tile-value">{myTotalLeft}</span>
            <span className="stat-tile-label">Your Cards</span>
            <span className="stat-tile-sub">{myReserve} reserve</span>
          </div>

          <div className="stat-tile">
            <span className="stat-tile-value">{oppTotalLeft}</span>
            <span className="stat-tile-label">Opponent</span>
            <span className="stat-tile-sub">{oppReserve} reserve</span>
          </div>
        </div>

        <div className="game-end-actions">
          <button
            type="button"
            className="parlour-btn parlour-btn-emerald parlour-btn-full"
            onClick={onPlayAgain}
            disabled={restarting}
            autoFocus
          >
            {restarting ? 'Setting New Table…' : 'Play Again'}
          </button>

          <div className="game-end-secondary-row">
            <button type="button" className="parlour-btn parlour-btn-brass" onClick={onBackToLobby}>
              Back to Lobby
            </button>
            <button type="button" className="parlour-btn parlour-btn-ghost" onClick={onClose}>
              Inspect Board
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
