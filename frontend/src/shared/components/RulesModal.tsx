import { useEffect } from 'react';

export interface RulesModalProps {
  open: boolean;
  onClose: () => void;
}

export function RulesModal({ open, onClose }: RulesModalProps) {
  useEffect(() => {
    if (!open) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [open, onClose]);

  if (!open) return null;

  return (
    <div
      className="rules-modal-backdrop"
      onClick={onClose}
      role="dialog"
      aria-modal="true"
      aria-labelledby="rules-modal-title"
    >
      <div className="rules-modal" onClick={(e) => e.stopPropagation()}>
        <header className="rules-header">
          <div className="rules-header-left">
            <div className="rules-emblem" aria-hidden="true">
              <svg width="20" height="20" viewBox="0 0 24 24" fill="none">
                <path
                  d="M12 2.5L21.5 12L12 21.5L2.5 12L12 2.5Z"
                  stroke="currentColor"
                  strokeWidth="1.6"
                  style={{ fill: 'rgba(var(--accent-rgb), 0.14)' }}
                />
                <path
                  d="M12 6.5C10.5 8.8 8 10.6 8 12.6C8 14 9.1 15 10.4 15C11.1 15 11.7 14.7 12 14.2C12.3 14.7 12.9 15 13.6 15C14.9 15 16 14 16 12.6C16 10.6 13.5 8.8 12 6.5ZM11.2 14.8L10.3 17.5H13.7L12.8 14.8H11.2Z"
                  fill="currentColor"
                />
              </svg>
            </div>
            <div>
              <h2 id="rules-modal-title" className="rules-title">
                Parlour Rulebook
              </h2>
              <p className="rules-subtitle">How to play &amp; win at Tonj</p>
            </div>
          </div>
          <button
            type="button"
            className="rules-close-btn"
            onClick={onClose}
            aria-label="Close rulebook"
          >
            ×
          </button>
        </header>

        <div className="rules-body">
          {/* 1. Setup */}
          <section className="rule-card">
            <div className="rule-card-head">
              <h3 className="rule-card-title">
                <span className="rule-step-num">1</span>
                Setup
              </h3>
            </div>
            <p className="rule-text">
              Two players each bring a full <strong>52-card deck</strong> (Royal Sapphire vs. Deep Burgundy).
              Your cards are divided into three personal piles around the shared felt table:
            </p>
            <div className="rule-visual-row">
              <span className="rule-mini-chip">
                <strong>Reserve</strong> — 13 cards, top face-up
              </span>
              <span className="rule-mini-chip">
                <strong>Hand</strong> — face-down draw stock
              </span>
              <span className="rule-mini-chip">
                <strong>Waste</strong> — face-up discard pile
              </span>
            </div>
            <p className="rule-text">
              Between both players sit <strong>8 shared Houses</strong> (4 left, 4 right) and{' '}
              <strong>8 center Foundations</strong> shared by both decks.
            </p>
          </section>

          {/* 2. Moving Cards */}
          <section className="rule-card">
            <div className="rule-card-head">
              <h3 className="rule-card-title">
                <span className="rule-step-num">2</span>
                Moving Cards
              </h3>
            </div>
            <div className="rule-move-grid">
              <div className="rule-move-box">
                <span className="rule-move-heading">Foundations (Center)</span>
                <div className="rule-visual-row">
                  <span className="rule-mini-card rule-mini-card-black">A♠</span>
                  <span className="rule-mini-card rule-mini-card-black">2♠</span>
                  <span className="rule-mini-card rule-mini-card-black">… K♠</span>
                </div>
                <span className="rule-move-desc">
                  Build <strong>up by suit</strong> from Ace to King. Any Ace starts an empty vault.
                </span>
              </div>

              <div className="rule-move-box">
                <span className="rule-move-heading">Houses (Left &amp; Right)</span>
                <div className="rule-visual-row">
                  <span className="rule-mini-card rule-mini-card-black">8♠</span>
                  <span className="rule-mini-card rule-mini-card-red">7♥</span>
                  <span className="rule-mini-card rule-mini-card-black">6♣</span>
                </div>
                <span className="rule-move-desc">
                  Build <strong>down in alternating colors</strong>. Any card may fill an empty House.
                </span>
              </div>

              <div className="rule-move-box">
                <span className="rule-move-heading">Opponent&apos;s Piles</span>
                <div className="rule-visual-row">
                  <span className="rule-mini-card rule-mini-card-red">6♥</span>
                  <span className="rule-mini-card rule-mini-card-red">7♥</span>
                  <span className="rule-mini-card rule-mini-card-red">8♥</span>
                </div>
                <span className="rule-move-desc">
                  Load onto your rival&apos;s <strong>Reserve</strong> or <strong>Waste</strong> if{' '}
                  <strong>same suit &amp; ±1 rank</strong>.
                </span>
              </div>
            </div>
          </section>

          {/* 3. Reserve Priority */}
          <section className="rule-card">
            <div className="rule-card-head">
              <h3 className="rule-card-title">
                <span className="rule-step-num">3</span>
                Reserve Priority &amp; Turn Flow
              </h3>
            </div>
            <p className="rule-text">
              On your turn, play as many legal moves as you can from your <strong>Reserve</strong>, top of{' '}
              <strong>Houses</strong>, or <strong>Waste</strong>. When stuck, draw one card from your{' '}
              <strong>Hand</strong> — if it cannot be played, discard it to your <strong>Waste</strong> to pass
              the turn. When your Hand runs dry, your Waste automatically flips back into your Hand.
            </p>
            <p className="rule-text">
              <strong>Reserve Priority:</strong> Your Reserve is your sharpest path to victory. Always check
              whether your top Reserve card (or any exposed card) can climb onto a <strong>Foundation</strong>{' '}
              before making another move or discarding.
            </p>
          </section>

          {/* 4. Auto-Tonj */}
          <section className="rule-card rule-card-tonj">
            <div className="rule-card-head">
              <h3 className="rule-card-title">
                <span className="rule-step-num">!</span>
                Auto-Tonj (Turn Steal)
              </h3>
              <span className="panel-chip">Instant Penalty</span>
            </div>
            <p className="rule-text">
              If a card can legally be placed on a <strong>Foundation</strong> and you overlook it — making a
              different move or discarding instead — <strong>Auto-Tonj</strong> fires immediately. The missed
              card flashes crimson, your turn is stolen on the spot, and your opponent takes command of the felt.
            </p>
          </section>

          {/* 5. Winning & Controls */}
          <section className="rule-card">
            <div className="rule-card-head">
              <h3 className="rule-card-title">
                <span className="rule-step-num">5</span>
                Winning &amp; Table Controls
              </h3>
            </div>
            <p className="rule-text">
              <strong>Winning:</strong> The first player to empty their <strong>Reserve</strong>,{' '}
              <strong>Hand</strong>, and <strong>Waste</strong> wins the match immediately (or if the opponent
              resigns).
            </p>
            <div className="rule-visual-row">
              <span className="rule-mini-chip">Click card → Click glowing gold slot</span>
              <span className="rule-mini-chip">Drag &amp; Drop directly</span>
              <span className="rule-mini-chip">Hold or double-click House to fan</span>
            </div>
          </section>
        </div>

        <footer className="rules-footer">
          <span className="rules-controls-hint">Press Esc anytime to return to the table.</span>
          <button
            type="button"
            className="parlour-btn parlour-btn-emerald"
            onClick={onClose}
            autoFocus
          >
            Back to Parlour
          </button>
        </footer>
      </div>
    </div>
  );
}
