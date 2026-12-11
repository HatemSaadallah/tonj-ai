/** Small line icons for the lobby's table-mode cards and nav pills. */

export function PvPIcon() {
  return (
    <svg width="18" height="18" viewBox="0 0 24 24" fill="none" aria-hidden="true">
      <rect x="4" y="5" width="10" height="14" rx="2" stroke="currentColor" strokeWidth="1.7" />
      <rect
        x="10"
        y="5"
        width="10"
        height="14"
        rx="2"
        style={{ fill: 'rgba(var(--surface-rgb), 0.9)' }}
        stroke="currentColor"
        strokeWidth="1.7"
      />
      <path d="M15 9.5L17 12L15 14.5L13 12L15 9.5Z" fill="currentColor" />
    </svg>
  );
}

export function AiCrownIcon() {
  return (
    <svg width="18" height="18" viewBox="0 0 24 24" fill="none" aria-hidden="true">
      <path
        d="M4 17.5L5.8 8.5L10 12L12 6.5L14 12L18.2 8.5L20 17.5H4Z"
        stroke="currentColor"
        strokeWidth="1.7"
        strokeLinejoin="round"
      />
      <path d="M5 20H19" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" />
    </svg>
  );
}

export function RankedIcon() {
  return (
    <svg width="18" height="18" viewBox="0 0 24 24" fill="none" aria-hidden="true">
      <path
        d="M12 3L19 6V11.5C19 15.8 16 19.3 12 21C8 19.3 5 15.8 5 11.5V6L12 3Z"
        stroke="currentColor"
        strokeWidth="1.7"
        strokeLinejoin="round"
      />
      <path d="M8.5 13L12 9.5L15.5 13M8.5 16.5L12 13L15.5 16.5" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

export function TrophyIcon() {
  return (
    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" aria-hidden="true">
      <path d="M7 4H17V9C17 11.8 14.8 14 12 14C9.2 14 7 11.8 7 9V4Z" stroke="currentColor" strokeWidth="1.8" />
      <path
        d="M7 6H4.5C4.5 8.5 5.6 10 7.4 10.4M17 6H19.5C19.5 8.5 18.4 10 16.6 10.4M12 14V17.5M8.5 20H15.5L14.8 17.5H9.2L8.5 20Z"
        stroke="currentColor"
        strokeWidth="1.8"
        strokeLinejoin="round"
      />
    </svg>
  );
}
