import { useState, useEffect } from 'react';
import { Link, useNavigate } from 'react-router-dom';
import { createMatch, joinMatch, getGuest } from '../api';

export function Dashboard() {
  const navigate = useNavigate();
  const [createMode, setCreateMode] = useState('pvp');
  const [createDifficulty, setCreateDifficulty] = useState('easy');
  const [inviteCode, setInviteCode] = useState('');
  const [loading, setLoading] = useState<'create' | 'join' | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [ready, setReady] = useState(false);

  useEffect(() => {
    getGuest().then(() => setReady(true)).catch(() => setReady(true));
  }, []);

  const handleCreate = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    setLoading('create');
    try {
      const match = await createMatch(createMode, createMode === 'pvai' ? createDifficulty : undefined);
      navigate(`/match/${match.id}`);
    } catch (err) {
      const msg = err instanceof Error ? err.message : 'Failed to create match';
      const isNetworkError = /fetch|network|connection|reset/i.test(msg);
      setError(isNetworkError
        ? 'Backend not reachable. Ensure Docker is running: docker compose up backend-dev mongodb ai-service'
        : msg);
    } finally {
      setLoading(null);
    }
  };

  const handleJoin = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    setLoading('join');
    try {
      const match = await joinMatch(inviteCode.trim());
      navigate(`/match/${match.id}`);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to join match');
    } finally {
      setLoading(null);
    }
  };

  return (
    <section className="space-y-6">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-3xl font-bold">Tonj Arena</h1>
          <p className="text-slate-300">Jawaker-style 2-player card battles. Pick a mode and jump in.</p>
        </div>
        <Link to="/login" className="pill text-sm text-slate-200">
          Sign in
        </Link>
      </div>

      {error && (
        <div className="rounded-lg bg-rose-600/20 border border-rose-500 p-4 text-rose-200 text-sm">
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
              <label className="text-sm text-slate-300">Mode</label>
              <select
                value={createMode}
                onChange={(e) => setCreateMode(e.target.value)}
                className="rounded border border-slate-700 bg-slate-900 p-2 text-sm w-full"
              >
                <option value="pvp">Player vs Player</option>
                <option value="pvai">Player vs AI</option>
              </select>
            </div>
            {createMode === 'pvai' && (
              <div className="flex flex-col gap-2">
                <label className="text-sm text-slate-300">Difficulty</label>
                <select
                  value={createDifficulty}
                  onChange={(e) => setCreateDifficulty(e.target.value)}
                  className="rounded border border-slate-700 bg-slate-900 p-2 text-sm w-full"
                >
                  <option value="easy">Easy</option>
                  <option value="medium">Medium</option>
                  <option value="hard">Hard</option>
                  <option value="insane">Insane</option>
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
