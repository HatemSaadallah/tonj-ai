import { useId } from 'react';

interface PlayerAvatarProps {
  /** Display name (used to pick a deterministic emblem/palette for opponents). */
  name: string;
  /** True for the local viewer, false for opponent. */
  isMe: boolean;
  /** True when the player is an AI persona (renders a subtle emblem badge). */
  isAi?: boolean;
  /** Highlight active-turn golden ring. */
  isActive?: boolean;
}

type CrestId = 'falcon-royal' | 'crescent-star' | 'dallah' | 'cedar-star' | 'compass' | 'lantern' | 'crown';

interface CrestStyle {
  id: CrestId;
  bgFrom: string;
  bgTo: string;
  stroke: string;
  accent: string;
}

const USER_CREST: CrestStyle = {
  id: 'falcon-royal',
  bgFrom: '#1a4f7a',
  bgTo: '#0c233a',
  stroke: '#f3d27a',
  accent: '#d4af37',
};

const OPPONENT_CRESTS: readonly CrestStyle[] = [
  { id: 'crescent-star', bgFrom: '#6e1d35', bgTo: '#2e0814', stroke: '#f3d27a', accent: '#e7b95a' },
  { id: 'dallah', bgFrom: '#1f5a5e', bgTo: '#0b292e', stroke: '#f3c182', accent: '#d98c45' },
  { id: 'cedar-star', bgFrom: '#235c3e', bgTo: '#0c281a', stroke: '#f0d484', accent: '#c9a13b' },
  { id: 'compass', bgFrom: '#4b2a6b', bgTo: '#1f0f33', stroke: '#e8d094', accent: '#c8a454' },
  { id: 'lantern', bgFrom: '#7a3b18', bgTo: '#331507', stroke: '#f6d488', accent: '#e09b3e' },
  { id: 'crown', bgFrom: '#293e6b', bgTo: '#101a33', stroke: '#e2e8f0', accent: '#cbd5e1' },
];

function hashName(name: string): number {
  let h = 2166136261;
  for (let i = 0; i < name.length; i++) {
    h ^= name.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return h >>> 0;
}

function CrestGlyph({ id, stroke, accent }: { id: CrestId; stroke: string; accent: string }) {
  switch (id) {
    case 'falcon-royal':
      // Stylized geometric Levantine falcon + 8-point crown crest for the player
      return (
        <g fill="none" stroke={stroke} strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round">
          <path d="M20 7.5L23.5 13L29 11L26.5 18.5L20 29L13.5 18.5L11 11L16.5 13L20 7.5Z" fill={accent} fillOpacity="0.22" />
          <path d="M16 17.5L20 14L24 17.5" />
          <circle cx="20" cy="11.5" r="1.2" fill={stroke} stroke="none" />
          <path d="M16.5 22L20 25L23.5 22" strokeOpacity="0.85" />
        </g>
      );
    case 'crescent-star':
      return (
        <g fill="none" stroke={stroke} strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round">
          <path
            d="M23.5 11.5A9 9 0 1 0 26.5 25.5A7.2 7.2 0 1 1 23.5 11.5Z"
            fill={accent}
            fillOpacity="0.28"
          />
          <path d="M25.5 14L26.4 16.4L28.8 17.3L26.4 18.2L25.5 20.6L24.6 18.2L22.2 17.3L24.6 16.4Z" fill={stroke} stroke="none" />
        </g>
      );
    case 'dallah':
      // Traditional Arabic coffee dallah silhouette
      return (
        <g fill="none" stroke={stroke} strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round">
          <path d="M17 12H22L23.5 17.5C24.5 20.5 24 25 22 28H16C14 25 13.5 20.5 14.5 17.5L17 12Z" fill={accent} fillOpacity="0.26" />
          <path d="M18 12L19.5 8.5L21 12" />
          <path d="M22.5 14.5C26 14.5 27.5 17 26.5 20C25.8 22 24.5 23 23.5 23.5" />
          <path d="M15 16.5C12.5 15.5 11 13.5 10.5 11.5C12.2 12.2 13.8 13.5 15.5 14.5" />
        </g>
      );
    case 'cedar-star':
      // 8-point Rub el Hizb / Levantine geometric star
      return (
        <g fill="none" stroke={stroke} strokeWidth="1.4" strokeLinejoin="round">
          <rect x="13" y="13" width="14" height="14" fill={accent} fillOpacity="0.22" />
          <rect x="13" y="13" width="14" height="14" transform="rotate(45 20 20)" fill={accent} fillOpacity="0.22" />
          <circle cx="20" cy="20" r="2.3" fill={stroke} stroke="none" />
        </g>
      );
    case 'compass':
      return (
        <g fill="none" stroke={stroke} strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round">
          <circle cx="20" cy="20" r="9.5" strokeOpacity="0.65" />
          <path d="M20 9.5L22.6 17.4L30.5 20L22.6 22.6L20 30.5L17.4 22.6L9.5 20L17.4 17.4Z" fill={accent} fillOpacity="0.28" />
          <circle cx="20" cy="20" r="1.8" fill={stroke} stroke="none" />
        </g>
      );
    case 'lantern':
      // Ornate fanoos / brass lantern
      return (
        <g fill="none" stroke={stroke} strokeWidth="1.45" strokeLinecap="round" strokeLinejoin="round">
          <path d="M18 9.5C18 8.3 22 8.3 22 9.5" />
          <path d="M15.5 13H24.5L26 17.5L23.5 26.5H16.5L14 17.5Z" fill={accent} fillOpacity="0.25" />
          <path d="M16 28.5H24" />
          <path d="M20 13V26.5" strokeOpacity="0.6" />
          <circle cx="20" cy="19.5" r="2" fill={stroke} stroke="none" />
        </g>
      );
    case 'crown':
      return (
        <g fill="none" stroke={stroke} strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round">
          <path d="M11 25L12.5 14L17 18.5L20 12L23 18.5L27.5 14L29 25Z" fill={accent} fillOpacity="0.28" />
          <path d="M12.5 27.5H27.5" />
          <circle cx="20" cy="10.5" r="1.2" fill={stroke} stroke="none" />
        </g>
      );
  }
}

export function PlayerAvatar({ name, isMe, isAi = false, isActive = false }: PlayerAvatarProps) {
  const crest = isMe ? USER_CREST : OPPONENT_CRESTS[hashName(name) % OPPONENT_CRESTS.length];
  const gradId = useId();

  return (
    <span
      className={`player-crest player-crest-md ${isActive ? 'player-crest-active' : ''} ${isMe ? 'player-crest-me' : 'player-crest-opp'}`}
      aria-hidden="true"
    >
      <svg className="player-crest-svg" viewBox="0 0 40 40" width="40" height="40">
        <defs>
          <radialGradient id={gradId} cx="35%" cy="30%" r="75%">
            <stop offset="0%" stopColor={crest.bgFrom} />
            <stop offset="100%" stopColor={crest.bgTo} />
          </radialGradient>
        </defs>
        <circle cx="20" cy="20" r="18.5" fill={`url(#${gradId})`} stroke={crest.accent} strokeWidth="1.5" />
        <circle cx="20" cy="20" r="15.2" fill="none" stroke={crest.stroke} strokeOpacity="0.32" strokeWidth="0.75" strokeDasharray="2 2" />
        <CrestGlyph id={crest.id} stroke={crest.stroke} accent={crest.accent} />
      </svg>
      {isAi && <span className="player-crest-bot-dot" title="AI opponent" />}
    </span>
  );
}
