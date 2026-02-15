const BASE = import.meta.env.VITE_API_URL || '';

export interface MatchMetadata {
  id: string;
  status: string;
  players: string[];
  invite_code: string;
  updated_at: string;
  winner: string | null;
  mode: string;
  ai_profile: string | null;
}

export async function getGuest(): Promise<{ guest_id: string }> {
  const res = await fetch(`${BASE}/api/guest`, { credentials: 'include' });
  if (!res.ok) throw new Error('Failed to get guest');
  return res.json();
}

export async function createMatch(mode: string, difficulty?: string): Promise<MatchMetadata> {
  const res = await fetch(`${BASE}/api/matches`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    credentials: 'include',
    body: JSON.stringify({ mode, difficulty: difficulty || null }),
  });
  if (!res.ok) throw new Error('Failed to create match');
  return res.json();
}

export async function joinMatch(inviteCode: string): Promise<MatchMetadata> {
  const res = await fetch(`${BASE}/api/matches/join`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    credentials: 'include',
    body: JSON.stringify({ invite_code: inviteCode }),
  });
  if (!res.ok) throw new Error('Failed to join match');
  return res.json();
}

export async function getMatch(id: string): Promise<MatchMetadata> {
  const res = await fetch(`${BASE}/api/matches/${id}`, { credentials: 'include' });
  if (!res.ok) throw new Error('Failed to get match');
  return res.json();
}
