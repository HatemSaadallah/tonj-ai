import type { MatchMode } from './game-types';

export const BASE: string = import.meta.env.VITE_API_URL || '';

export type AiDifficulty = 'easy' | 'medium' | 'hard' | 'insane';

export type MatchStatus = 'waiting' | 'active' | 'finished';

/** Mirrors `MatchMetadata` in src/app/state.rs. */
export interface MatchMetadata {
  id: string;
  status: MatchStatus;
  /** Display names ("Player 1", "AI Falcon"), never user IDs. */
  players: string[];
  invite_code: string;
  updated_at: string;
  winner: string | null;
  mode: MatchMode;
  ai_profile: string | null;
  /** The caller's seat. */
  viewer_index: number;
}

export interface GuestInfo {
  guest_id: string;
  authenticated: boolean;
  email: string | null;
}

export interface AuthUser {
  id: string;
  email: string;
}

export interface AuthProviders {
  google: boolean;
}

/** An HTTP error with the status code kept so callers can react to specific failures. */
export class ApiError extends Error {
  readonly status: number;

  constructor(status: number, message: string) {
    super(message);
    this.name = 'ApiError';
    this.status = status;
  }
}

/** The message of a thrown Error, or `fallback` for anything else. */
export function errorMessage(err: unknown, fallback: string): string {
  return err instanceof Error ? err.message : fallback;
}

/** Human-readable messages per status code; anything unlisted falls back to the server's text. */
type StatusMessages = Partial<Record<number, string>>;

const COMMON_MESSAGES: StatusMessages = {
  429: 'Too many requests. Please wait a moment and try again.',
};

async function serverErrorText(res: Response): Promise<string | null> {
  const text = await res.text().catch(() => '');
  if (!text) return null;
  try {
    const body: unknown = JSON.parse(text);
    if (body && typeof body === 'object') {
      const record = body as Record<string, unknown>;
      const message = record.error ?? record.message ?? record.reason;
      if (typeof message === 'string' && message) return message;
    }
  } catch {
    // Not JSON: use the plain text body if it is short enough to show.
  }
  return text.length <= 200 ? text : null;
}

async function request(
  path: string,
  init: RequestInit,
  fallback: string,
  messages: StatusMessages = {},
): Promise<Response> {
  const res = await fetch(`${BASE}${path}`, { credentials: 'include', ...init });
  if (res.ok) return res;
  const known = messages[res.status] ?? COMMON_MESSAGES[res.status];
  const message = known ?? (await serverErrorText(res)) ?? `${fallback} (HTTP ${res.status})`;
  throw new ApiError(res.status, message);
}

function jsonInit(method: 'POST', body: unknown): RequestInit {
  return {
    method,
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  };
}

export async function getGuest(): Promise<GuestInfo> {
  const res = await request('/api/guest', {}, 'Failed to start a guest session');
  return res.json();
}

export async function login(email: string, password: string): Promise<AuthUser> {
  const res = await request('/api/auth/login', jsonInit('POST', { email, password }), 'Sign in failed', {
    400: 'Please enter a valid email and password.',
    401: 'Invalid credentials.',
  });
  return res.json();
}

export async function register(email: string, password: string): Promise<AuthUser> {
  const res = await request(
    '/api/auth/register',
    jsonInit('POST', { email, password }),
    'Account creation failed',
    { 409: 'Email already registered.' },
  );
  return res.json();
}

export async function logout(): Promise<void> {
  await request('/api/auth/logout', { method: 'POST' }, 'Sign out failed');
}

export async function getAuthProviders(): Promise<AuthProviders> {
  const res = await request('/api/auth/providers', {}, 'Failed to load sign-in options');
  return res.json();
}

export const googleAuthUrl = `${BASE}/api/auth/google`;

export async function createMatch(mode: MatchMode, difficulty?: AiDifficulty): Promise<MatchMetadata> {
  const body: { mode: MatchMode; difficulty?: AiDifficulty } = { mode };
  if (difficulty) {
    body.difficulty = difficulty;
  }
  const res = await request('/api/matches', jsonInit('POST', body), 'Failed to create match');
  return res.json();
}

export async function joinMatch(inviteCode: string): Promise<MatchMetadata> {
  const res = await request(
    '/api/matches/join',
    jsonInit('POST', { invite_code: inviteCode }),
    'Failed to join match',
    { 404: 'Match not found. Check the invite code.', 409: 'Match full.' },
  );
  return res.json();
}
