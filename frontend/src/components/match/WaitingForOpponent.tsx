import { useEffect, useRef, useState } from 'react';
import { copyText } from '../../clipboard';

interface WaitingForOpponentProps {
  inviteCode: string;
}

type CopyTarget = 'code' | 'link';

const FEEDBACK_MS = 2000;

/** The lobby opens with `?invite=CODE` and pre-fills the join form. */
function inviteLink(code: string): string {
  return `${window.location.origin}/?invite=${encodeURIComponent(code)}`;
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
    <div className="rounded-xl panel p-6 text-center space-y-4 waiting-panel" aria-live="polite">
      <h2 className="text-2xl font-bold">Waiting for Opponent</h2>
      <p className="text-slate-300">Share the invite code with a friend. The game starts as soon as they join.</p>

      <div>
        <div className="text-xs text-slate-400 mb-2">Invite Code</div>
        <div className="invite-code" aria-label={`Invite code ${inviteCode}`}>
          {inviteCode}
        </div>
      </div>
      <div className="flex flex-wrap gap-3 justify-center">
        <button
          type="button"
          className="rounded bg-sky-600 px-4 py-2 text-sm font-semibold"
          onClick={() => void copy('code', inviteCode)}
        >
          {copied === 'code' ? 'Copied!' : 'Copy Invite Code'}
        </button>
        <button
          type="button"
          className="rounded bg-slate-700 px-4 py-2 text-sm font-semibold"
          onClick={() => void copy('link', inviteLink(inviteCode))}
        >
          {copied === 'link' ? 'Copied!' : 'Copy Link'}
        </button>
      </div>
      {copyFailed && (
        <p className="text-xs text-rose-200">Couldn&apos;t copy automatically. Select the code above and copy it.</p>
      )}

      <div className="waiting-spinner" aria-hidden />
    </div>
  );
}
