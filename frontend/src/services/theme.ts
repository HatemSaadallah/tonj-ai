import type { PlayerTheme } from '@/engine/types';

export type { PlayerTheme } from '@/engine/types';

export interface ThemeMeta {
  id: PlayerTheme;
  name: string;
  tagline: string;
  /** Preview colours in order: felt, accent trim, deck back. */
  swatches: [felt: string, accent: string, deck: string];
  /** Browser chrome colour (`<meta name="theme-color">`) while the theme is active. */
  chrome: string;
}

export const DEFAULT_THEME: PlayerTheme = 'velvet';

export const THEMES: readonly ThemeMeta[] = [
  {
    id: 'velvet',
    name: 'Velvet & Brass',
    tagline: 'Emerald baize, brushed gold, mahogany rail',
    swatches: ['#116245', '#d4af37', '#7a1830'],
    chrome: '#07110e',
  },
  {
    id: 'midnight',
    name: 'Midnight Royal',
    tagline: 'Sapphire felt, platinum & champagne trim',
    swatches: ['#173a63', '#e2c792', '#4a3c8c'],
    chrome: '#060b16',
  },
  {
    id: 'crimson',
    name: 'Damascus Crimson',
    tagline: 'Burgundy velvet, antique rose-gold',
    swatches: ['#64192b', '#e6a87c', '#2d4b3f'],
    chrome: '#11080e',
  },
  {
    id: 'oasis',
    name: 'Desert Oasis',
    tagline: 'Turquoise felt, burnished copper, cedar',
    swatches: ['#115e63', '#e09145', '#1a3f7a'],
    chrome: '#120e0a',
  },
];

/** Read by the inline script in index.html, which paints the cached theme before first paint. */
const STORAGE_KEY = 'tonj_theme';
const THEME_IDS = new Set<string>(THEMES.map((t) => t.id));
const THEME_EVENT = 'tonj-theme-change';

export function isPlayerTheme(value: unknown): value is PlayerTheme {
  return typeof value === 'string' && THEME_IDS.has(value);
}

function syncChromeColor(theme: PlayerTheme): void {
  const meta = document.querySelector<HTMLMetaElement>('meta[name="theme-color"]');
  const chrome = THEMES.find((t) => t.id === theme)?.chrome;
  if (meta && chrome) meta.content = chrome;
}

/** The theme currently painted on the document. */
export function currentTheme(): PlayerTheme {
  const painted = document.documentElement.dataset.theme;
  return isPlayerTheme(painted) ? painted : DEFAULT_THEME;
}

/** Paint a theme, cache it for the next page load, and tell mounted pickers. */
export function applyTheme(theme: PlayerTheme): void {
  document.documentElement.dataset.theme = theme;
  syncChromeColor(theme);
  try {
    window.localStorage.setItem(STORAGE_KEY, theme);
  } catch {
    // Not persisting locally is fine: the server copy still restores it on the next visit.
  }
  window.dispatchEvent(new CustomEvent<PlayerTheme>(THEME_EVENT, { detail: theme }));
}

/** Subscribe to theme changes from any picker; returns the unsubscribe function. */
export function subscribeTheme(listener: () => void): () => void {
  window.addEventListener(THEME_EVENT, listener);
  return () => window.removeEventListener(THEME_EVENT, listener);
}

/** Adopt the server's saved theme when it differs from what is painted. */
export function hydrateTheme(serverTheme: unknown): void {
  if (isPlayerTheme(serverTheme) && serverTheme !== currentTheme()) {
    applyTheme(serverTheme);
  }
}
