import { useEffect, useState } from 'react';
import type { FormEvent, ReactNode } from 'react';
import { Link, useNavigate, useSearchParams } from 'react-router-dom';
import { createMatch, errorMessage, getGuest, joinMatch, logout } from '@/services/api';
import type { AiDifficulty, GuestSession } from '@/services/api';
import { classNames } from '@/shared/utils/classNames';
import { Card } from '@/shared/components/Card';
import { LeaderboardModal } from '@/features/lobby/components/LeaderboardModal';
import { AiCrownIcon, PvPIcon, RankedIcon, TrophyIcon } from '@/features/lobby/components/LobbyIcons';
import { ParlourBrand } from '@/shared/components/ParlourBrand';
import { RankedSearchCard } from '@/features/lobby/components/RankedSearchCard';
import { RulesModal } from '@/shared/components/RulesModal';
import { ThemePicker } from '@/shared/components/ThemePicker';
import type { Card as CardType, MatchMode } from '@/engine/types';
import { useRankedQueue } from '@/features/lobby/hooks/useRankedQueue';

const HERO_CARDS: { key: string; slotClass: string; card: CardType }[] = [
  { key: 'left', slotClass: 'hero-fan-left', card: { suit: 'Hearts', rank: 'Queen', deck_id: 0 } },
  { key: 'center', slotClass: 'hero-fan-center', card: { suit: 'Spades', rank: 'Ace', deck_id: 0 } },
  { key: 'right', slotClass: 'hero-fan-right', card: { suit: 'Diamonds', rank: 'King', deck_id: 1 } },
];

const DIFFICULTIES: { value: AiDifficulty; label: string; flavor: string }[] = [
  { value: 'easy', label: 'Easy', flavor: 'Casual' },
  { value: 'medium', label: 'Medium', flavor: 'Balanced' },
  { value: 'hard', label: 'Hard', flavor: 'Tactical' },
  { value: 'insane', label: 'Insane', flavor: 'Master' },
];

/** The lobby's table modes: a ranked queue seat, or one of the server's match modes. */
type LobbyMode = 'ranked' | MatchMode;

const LOBBY_MODES: { value: LobbyMode; title: string; desc: string; icon: ReactNode }[] = [
  { value: 'ranked', title: 'Ranked Match', desc: 'Matched by Elo. Your rating is on the line', icon: <RankedIcon /> },
  { value: 'pvp', title: 'Private Table', desc: 'Create a table & share an invite code', icon: <PvPIcon /> },
  { value: 'pvai', title: 'Challenge AI', desc: 'Instant match against Tonj AI', icon: <AiCrownIcon /> },
];

function isNetworkFailure(err: unknown): boolean {
  // fetch() rejects with a TypeError when the server cannot be reached at all.
  return err instanceof TypeError;
}

function EloBadge({ session }: { session: GuestSession | null }) {
  if (session?.elo == null) return null;
  const tier = session.rank_tier;
  const record = `${session.wins ?? 0}W – ${session.losses ?? 0}L`;
  const label = tier ? `Elo ${session.elo}, ${tier}` : `Elo ${session.elo}`;
  return (
    <span className="elo-badge" title={`${label} · ${record}`} aria-label={label}>
      <span className="elo-badge-value elo-mono">{session.elo}</span>
      {tier && (
        <>
          <span className="elo-badge-sep" aria-hidden="true">
            ·
          </span>
          <span className="elo-badge-tier">{tier}</span>
        </>
      )}
    </span>
  );
}

function ctaLabel(ready: boolean, mode: LobbyMode, creating: boolean, joiningQueue: boolean): string {
  if (!ready) return 'Connecting…';
  if (mode === 'ranked') return joiningQueue ? 'Entering the Queue…' : 'Find Ranked Match';
  if (creating) return 'Setting the Table…';
  return mode === 'pvp' ? 'Create Private Table' : 'Deal Match';
}

function AccountStatus({ session, onSignOut }: { session: GuestSession | null; onSignOut: () => void }) {
  if (session?.authenticated) {
    const email = session.email ?? 'Signed in';
    const initial = email.charAt(0).toUpperCase() || 'P';
    return (
      <div className="account-chip">
        <span className="account-avatar" aria-hidden="true">
          {initial}
        </span>
        <span className="account-email" title={email}>
          {email}
        </span>
        <button type="button" className="parlour-pill parlour-pill-ghost" onClick={onSignOut}>
          Sign Out
        </button>
      </div>
    );
  }
  return (
    <div className="account-chip">
      <span className="account-guest-tag">Guest</span>
      <Link to="/login" className="parlour-pill parlour-pill-brass">
        Sign In
      </Link>
    </div>
  );
}

export function DashboardPage() {
  const navigate = useNavigate();
  const [searchParams] = useSearchParams();
  const [createMode, setCreateMode] = useState<LobbyMode>('ranked');
  const [createDifficulty, setCreateDifficulty] = useState<AiDifficulty>('easy');
  const [inviteCode, setInviteCode] = useState(() => searchParams.get('invite') ?? '');
  const [loading, setLoading] = useState<'create' | 'join' | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [session, setSession] = useState<GuestSession | null>(null);
  const [ready, setReady] = useState(false);
  const [rulesOpen, setRulesOpen] = useState(false);
  const [leaderboardOpen, setLeaderboardOpen] = useState(false);
  const rankedQueue = useRankedQueue();
  const shownError = error ?? rankedQueue.error;

  useEffect(() => {
    let cancelled = false;
    getGuest().then(
      (info) => {
        if (cancelled) return;
        setSession(info);
        setReady(true);
      },
      (err: unknown) => {
        if (cancelled) return;
        setReady(true);
        if (isNetworkFailure(err)) setError('Backend not reachable. Is the server running?');
      },
    );
    return () => {
      cancelled = true;
    };
  }, []);

  const handleSignOut = async () => {
    setError(null);
    try {
      await logout();
      setSession(await getGuest());
    } catch (err) {
      setError(errorMessage(err, 'Sign out failed'));
    }
  };

  const handleCreate = async (e: FormEvent) => {
    e.preventDefault();
    setError(null);
    if (createMode === 'ranked') {
      await rankedQueue.findMatch();
      return;
    }
    setLoading('create');
    try {
      const match = await createMatch(createMode, createMode === 'pvai' ? createDifficulty : undefined);
      navigate(`/match/${match.id}`);
    } catch (err) {
      setError(
        isNetworkFailure(err)
          ? 'Backend not reachable. Ensure Docker is running: docker compose up backend-dev mongodb ai-service'
          : errorMessage(err, 'Failed to create match'),
      );
    } finally {
      setLoading(null);
    }
  };

  const handleJoin = async (e: FormEvent) => {
    e.preventDefault();
    setError(null);
    setLoading('join');
    try {
      const match = await joinMatch(inviteCode.trim());
      navigate(`/match/${match.id}`);
    } catch (err) {
      setError(errorMessage(err, 'Failed to join match'));
    } finally {
      setLoading(null);
    }
  };

  const dismissError = () => {
    setError(null);
    rankedQueue.clearError();
  };

  return (
    <div className="page-shell">
      <header className="parlour-nav">
        <ParlourBrand />

        <nav className="parlour-nav-actions" aria-label="Primary navigation">
          <button
            type="button"
            className="parlour-pill"
            onClick={() => setRulesOpen(true)}
          >
            How to Play
          </button>
          <button
            type="button"
            className="parlour-pill"
            onClick={() => setLeaderboardOpen(true)}
            aria-label="Leaderboard"
          >
            <TrophyIcon />
            <span className="nav-pill-label">Leaderboard</span>
          </button>
          <EloBadge session={session} />
          <ThemePicker />
          <AccountStatus session={session} onSignOut={() => void handleSignOut()} />
        </nav>
      </header>

      <main className="page-main">
        {shownError && (
          <div className="parlour-alert" role="alert">
            <span>{shownError}</span>
            <button
              type="button"
              className="parlour-alert-close"
              onClick={dismissError}
              aria-label="Dismiss error"
            >
              ×
            </button>
          </div>
        )}

        {/* Atmospheric Hero Banner */}
        <section className="lobby-hero" aria-labelledby="lobby-hero-heading">
          <div className="hero-copy">
            <span className="hero-eyebrow">
              <span className="hero-eyebrow-dot" aria-hidden="true" />
              2-Player Levantine Card Duel
            </span>
            <h1 id="lobby-hero-heading" className="hero-title">
              Command the Felt.
            </h1>
            <p className="hero-subtitle">
              Clear your Reserve, outmaneuver your rival&apos;s piles, and strike TONJ on every missed foundation.
            </p>
            <button
              type="button"
              className="hero-rules-link"
              onClick={() => setRulesOpen(true)}
            >
              Learn the Rules →
            </button>
          </div>

          <div className="hero-card-fan" aria-hidden="true">
            {HERO_CARDS.map(({ key, slotClass, card }) => (
              <div key={key} className={`hero-fan-slot ${slotClass}`}>
                <Card card={card} />
              </div>
            ))}
          </div>
        </section>

        {/* Main Action Grid */}
        <section className="lobby-grid" aria-label="Start or join a match">
          <div className="parlour-panel">
            <div className="panel-header">
              <h2 className="panel-title">Start a Table</h2>
              <span className="panel-chip">
                {rankedQueue.search ? 'Searching' : createMode === 'ranked' ? 'Elo on the Line' : 'Instant Seat'}
              </span>
            </div>

            {rankedQueue.search ? (
              <RankedSearchCard search={rankedQueue.search} onCancel={() => void rankedQueue.cancel()} />
            ) : (
              <form onSubmit={handleCreate} className="lobby-form">
                <div className="field-group">
                  <span id="mode-group-label" className="field-label">
                    Table Mode
                  </span>
                  <div className="mode-grid mode-grid-3" role="radiogroup" aria-labelledby="mode-group-label">
                    {LOBBY_MODES.map((mode) => {
                      const active = createMode === mode.value;
                      return (
                        <button
                          key={mode.value}
                          type="button"
                          role="radio"
                          aria-checked={active}
                          className={classNames('mode-card', active && 'mode-card-active')}
                          onClick={() => setCreateMode(mode.value)}
                        >
                          <span className="mode-card-top">
                            <span className="mode-card-icon">{mode.icon}</span>
                            <span className="mode-card-radio" aria-hidden="true" />
                          </span>
                          <span className="mode-card-title">{mode.title}</span>
                          <span className="mode-card-desc">{mode.desc}</span>
                        </button>
                      );
                    })}
                  </div>
                </div>

                {createMode === 'pvai' && (
                  <div className="field-group">
                    <span id="difficulty-group-label" className="field-label">
                      AI Difficulty
                    </span>
                    <div className="difficulty-grid" role="radiogroup" aria-labelledby="difficulty-group-label">
                      {DIFFICULTIES.map((d) => {
                        const active = createDifficulty === d.value;
                        return (
                          <button
                            key={d.value}
                            type="button"
                            role="radio"
                            aria-checked={active}
                            className={classNames(
                              'difficulty-pill',
                              active && 'difficulty-pill-active',
                              d.value === 'insane' && 'difficulty-pill-insane',
                            )}
                            onClick={() => setCreateDifficulty(d.value)}
                          >
                            <span className="difficulty-pill-label">{d.label}</span>
                            <span className="difficulty-pill-flavor">{d.flavor}</span>
                          </button>
                        );
                      })}
                    </div>
                  </div>
                )}

                {createMode === 'ranked' && session?.elo != null && (
                  <p className="ranked-hint">
                    You&apos;ll be paired with a rival near <span className="elo-mono">{session.elo}</span> Elo
                    {session.rank_tier ? ` (${session.rank_tier})` : ''}. The search widens the longer you wait.
                  </p>
                )}

                <button
                  type="submit"
                  disabled={loading !== null || rankedQueue.joining || !ready}
                  className="parlour-btn parlour-btn-emerald parlour-btn-full"
                >
                  {ctaLabel(ready, createMode, loading === 'create', rankedQueue.joining)}
                </button>
              </form>
            )}
          </div>

          <div className="parlour-panel join-panel">
            <div>
              <div className="panel-header">
                <h2 className="panel-title">Join a Table</h2>
                <span className="panel-chip">Invite Code</span>
              </div>

              <form onSubmit={handleJoin} className="lobby-form">
                <div className="field-group">
                  <label htmlFor="invite-code-input" className="field-label">
                    Table Code
                  </label>
                  <input
                    id="invite-code-input"
                    type="text"
                    value={inviteCode}
                    onChange={(e) => setInviteCode(e.target.value)}
                    placeholder="Enter 6-character code"
                    aria-label="Invite code"
                    autoComplete="off"
                    spellCheck={false}
                    className="invite-input"
                  />
                </div>

                <button
                  type="submit"
                  disabled={loading !== null || !inviteCode.trim()}
                  className="parlour-btn parlour-btn-brass parlour-btn-full"
                >
                  {loading === 'join' ? 'Taking Seat…' : 'Take Your Seat'}
                </button>
              </form>
            </div>

            <p className="join-helper">
              Have an invite link from a friend? Opening it fills the table code automatically.
            </p>
          </div>
        </section>

        {/* Parlour Quick-Reference Strip */}
        <section className="lobby-tips" aria-label="Quick rules overview">
          <div className="tip-card">
            <span className="tip-badge" aria-hidden="true">
              A→K
            </span>
            <div>
              <h3 className="tip-title">Foundations</h3>
              <p className="tip-desc">Build center vaults upward by suit from Ace to King.</p>
            </div>
          </div>

          <div className="tip-card">
            <span className="tip-badge" aria-hidden="true">
              ♠♥↓
            </span>
            <div>
              <h3 className="tip-title">Houses Alternating</h3>
              <p className="tip-desc">Stack descending alternating colors across the 8 houses.</p>
            </div>
          </div>

          <div className="tip-card">
            <span className="tip-badge tip-badge-crimson" aria-hidden="true">
              TONJ
            </span>
            <div>
              <h3 className="tip-title">Auto-Tonj Steal</h3>
              <p className="tip-desc">Overlook a foundation play and forfeit your turn instantly.</p>
            </div>
          </div>

          <button
            type="button"
            className="parlour-pill parlour-pill-brass"
            onClick={() => setRulesOpen(true)}
          >
            Full Rulebook →
          </button>
        </section>
      </main>

      <RulesModal open={rulesOpen} onClose={() => setRulesOpen(false)} />
      <LeaderboardModal open={leaderboardOpen} onClose={() => setLeaderboardOpen(false)} />
    </div>
  );
}
