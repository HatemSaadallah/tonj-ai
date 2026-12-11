import { useState, useEffect } from 'react';
import type { FormEvent } from 'react';
import { Link, useNavigate, useSearchParams } from 'react-router-dom';
import { createMatch, errorMessage, getGuest, joinMatch, logout } from '../api';
import type { AiDifficulty, GuestInfo } from '../api';
import type { MatchMode } from '../game-types';

const MODES: { value: MatchMode; label: string }[] = [
  { value: 'pvp', label: 'Player vs Player' },
  { value: 'pvai', label: 'Player vs AI' },
];

const DIFFICULTIES: { value: AiDifficulty; label: string }[] = [
  { value: 'easy', label: 'Easy' },
  { value: 'medium', label: 'Medium' },
  { value: 'hard', label: 'Hard' },
  { value: 'insane', label: 'Insane' },
];

function isNetworkFailure(err: unknown): boolean {
  // fetch() rejects with a TypeError when the server cannot be reached at all.
  return err instanceof TypeError;
}

function AccountStatus({ session, onSignOut }: { session: GuestInfo | null; onSignOut: () => void }) {
  if (session?.authenticated) {
    return (
      <div className="flex items-center gap-3">
        <span className="text-sm text-slate-300">{session.email ?? 'Signed in'}</span>
        <button type="button" className="pill text-sm text-slate-200" onClick={onSignOut}>
          Sign Out
        </button>
      </div>
    );
  }
  return (
    <Link to="/login" className="pill text-sm text-slate-200">
      Sign in
    </Link>
  );
}

export function Dashboard() {
  const navigate = useNavigate();
  const [searchParams] = useSearchParams();
  const [createMode, setCreateMode] = useState<MatchMode>('pvp');
  const [createDifficulty, setCreateDifficulty] = useState<AiDifficulty>('easy');
  const [inviteCode, setInviteCode] = useState(() => searchParams.get('invite') ?? '');
  const [loading, setLoading] = useState<'create' | 'join' | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [session, setSession] = useState<GuestInfo | null>(null);
  const [ready, setReady] = useState(false);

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

  return (
    <section className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-3xl font-bold">Tonj Arena</h1>
          <p className="text-slate-300">Jawaker-style 2-player card battles. Pick a mode and jump in.</p>
        </div>
        <AccountStatus session={session} onSignOut={() => void handleSignOut()} />
      </div>

      {error && (
        <div className="rounded-lg bg-rose-600/20 border border-rose-500 p-4 text-rose-200 text-sm" role="alert">
          {error}
        </div>
      )}

      <div className="grid gap-6 md:grid-cols-2">
        <div className="rounded-xl panel p-5 space-y-4">
          <div className="flex items-center justify-between">
            <h2 className="text-xl font-semibold">Create Match</h2>
            <div className="chip text-xs text-slate-300 p-2 rounded">Instant Start</div>
          </div>
          <form onSubmit={handleCreate} className="space-y-3">
            <div className="flex flex-col gap-2">
              <label htmlFor="create-mode" className="text-sm text-slate-300">
                Mode
              </label>
              <select
                id="create-mode"
                value={createMode}
                onChange={(e) => {
                  const mode = MODES.find((m) => m.value === e.target.value);
                  if (mode) setCreateMode(mode.value);
                }}
                className="rounded border border-slate-700 bg-slate-900 p-2 text-sm w-full"
              >
                {MODES.map((m) => (
                  <option key={m.value} value={m.value}>
                    {m.label}
                  </option>
                ))}
              </select>
            </div>
            {createMode === 'pvai' && (
              <div className="flex flex-col gap-2">
                <label htmlFor="create-difficulty" className="text-sm text-slate-300">
                  Difficulty
                </label>
                <select
                  id="create-difficulty"
                  value={createDifficulty}
                  onChange={(e) => {
                    const difficulty = DIFFICULTIES.find((d) => d.value === e.target.value);
                    if (difficulty) setCreateDifficulty(difficulty.value);
                  }}
                  className="rounded border border-slate-700 bg-slate-900 p-2 text-sm w-full"
                >
                  {DIFFICULTIES.map((d) => (
                    <option key={d.value} value={d.value}>
                      {d.label}
                    </option>
                  ))}
                </select>
              </div>
            )}
            <button
              type="submit"
              disabled={loading !== null || !ready}
              className="rounded bg-emerald-600 px-4 py-2 text-sm font-semibold w-full disabled:opacity-50"
            >
              {!ready ? 'Connecting...' : loading === 'create' ? 'Creating...' : 'Enter Match'}
            </button>
          </form>
        </div>

        <div className="rounded-xl panel p-5 space-y-4">
          <div className="flex items-center justify-between">
            <h2 className="text-xl font-semibold">Join Match</h2>
            <div className="chip text-xs text-slate-300 p-2 rounded">Invite Code</div>
          </div>
          <form onSubmit={handleJoin} className="space-y-3">
            <input
              type="text"
              value={inviteCode}
              onChange={(e) => setInviteCode(e.target.value)}
              placeholder="Invite code"
              aria-label="Invite code"
              className="w-full rounded border border-slate-700 bg-slate-900 p-2 text-sm"
            />
            <button
              type="submit"
              disabled={loading !== null || !inviteCode.trim()}
              className="rounded bg-sky-600 px-4 py-2 text-sm font-semibold w-full disabled:opacity-50"
            >
              {loading === 'join' ? 'Joining...' : 'Join Match'}
            </button>
          </form>
        </div>
      </div>

      <div className="rounded-xl card p-5">
        <div className="flex items-center justify-between">
          <div>
            <h3 className="text-lg font-semibold">Quick Tips</h3>
            <p className="text-sm text-slate-300">
              Aces start foundations. Houses build down with alternating colors. Interrupt with TONJ when possible.
            </p>
          </div>
          <div className="stack">
            <div className="stack-card" />
            <div className="stack-card" />
            <div className="stack-card" />
          </div>
        </div>
      </div>
    </section>
  );
}
