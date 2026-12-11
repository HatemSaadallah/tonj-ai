import { useEffect, useRef, useState } from 'react';
import { copyText } from '@/shared/utils/clipboard';

interface WaitingForOpponentProps {
  inviteCode: string;
}

type CopyTarget = 'code' | 'link';

const FEEDBACK_MS = 2000;

/** The lobby opens with `?invite=CODE` and pre-fills the join form. */
function inviteLink(code: string): string {
  return `${window.location.origin}/?invite=${encodeURIComponent(code)}`;
}

function CopyIcon() {
  return (
    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" aria-hidden="true">
      <rect x="9" y="9" width="11" height="11" rx="2" stroke="currentColor" strokeWidth="1.8" />
      <path
        d="M15 9V6C15 4.9 14.1 4 13 4H6C4.9 4 4 4.9 4 6V13C4 14.1 4.9 15 6 15H9"
        stroke="currentColor"
        strokeWidth="1.8"
      />
    </svg>
  );
}

function LinkIcon() {
  return (
    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" aria-hidden="true">
      <path
        d="M10 14L14 10M8.5 15.5L6.5 17.5C5.1 18.9 5.1 21.1 6.5 22.5C7.9 23.9 10.1 23.9 11.5 22.5L13.5 20.5M15.5 8.5L17.5 6.5C18.9 5.1 18.9 2.9 17.5 1.5C16.1 0.1 13.9 0.1 12.5 1.5L10.5 3.5"
        stroke="currentColor"
        strokeWidth="1.8"
        strokeLinecap="round"
        transform="scale(0.84) translate(2 2)"
      />
    </svg>
  );
}

function CheckIcon() {
  return (
    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" aria-hidden="true">
      <path
        d="M5 12.5L9.5 17L19 7.5"
        stroke="currentColor"
        strokeWidth="2.2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

export function WaitingForOpponent({ inviteCode }: WaitingForOpponentProps) {
  const [copied, setCopied] = useState<CopyTarget | null>(null);
  const [copyFailed, setCopyFailed] = useState(false);
  const feedbackTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(
    () => () => {
      if (feedbackTimer.current !== null) clearTimeout(feedbackTimer.current);
    },
    [],
  );

  const copy = async (target: CopyTarget, text: string) => {
    const ok = await copyText(text);
    setCopyFailed(!ok);
    setCopied(ok ? target : null);
    if (feedbackTimer.current !== null) clearTimeout(feedbackTimer.current);
    feedbackTimer.current = setTimeout(() => setCopied(null), FEEDBACK_MS);
  };

  return (
    <div className="waiting-card" aria-live="polite">
      <div className="waiting-emblem" aria-hidden="true">
        <span className="waiting-ring-outer" />
        <span className="waiting-ring-inner" />
        <span className="waiting-emblem-core">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none">
            <path d="M12 3L20 12L12 21L4 12L12 3Z" stroke="currentColor" strokeWidth="1.8" />
          </svg>
        </span>
      </div>

      <h2 className="waiting-title">Waiting for Opponent</h2>
      <p className="waiting-desc">
        Share this invite code with a friend. The deal begins the moment they take a seat.
      </p>

      <div className="invite-code-wrap">
        <span className="invite-code-label">Table Invite Code</span>
        <div className="invite-code-box" aria-label={`Invite code ${inviteCode}`}>
          {inviteCode}
        </div>
      </div>

      <div className="waiting-actions">
        <button
          type="button"
          className="parlour-btn parlour-btn-brass"
          onClick={() => void copy('code', inviteCode)}
        >
          {copied === 'code' ? <CheckIcon /> : <CopyIcon />}
          {copied === 'code' ? 'Copied!' : 'Copy Code'}
        </button>
        <button
          type="button"
          className="parlour-btn parlour-btn-ghost"
          onClick={() => void copy('link', inviteLink(inviteCode))}
        >
          {copied === 'link' ? <CheckIcon /> : <LinkIcon />}
          {copied === 'link' ? 'Link Copied!' : 'Copy Invite Link'}
        </button>
      </div>

      {copyFailed && (
        <p className="waiting-copy-error">
          Couldn&apos;t copy automatically. Select the code above and copy it.
        </p>
      )}

      <div className="waiting-status-note">
        <span className="waiting-pulse-dot" aria-hidden="true" />
        <span>Listening for your opponent to join…</span>
      </div>
    </div>
  );
}
