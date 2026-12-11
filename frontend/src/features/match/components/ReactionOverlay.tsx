import { useCallback, useEffect, useRef, useState } from 'react';
import type { CSSProperties, KeyboardEvent } from 'react';
import { REACTION_KINDS } from '@/engine/types';
import type { ReactionEvent, ReactionKind } from '@/engine/types';
import { useDismissOnOutsidePointer } from '@/shared/hooks/useDismissOnOutsidePointer';

/** Mirrors the server's `REACTION_COOLDOWN` (src/app/chat.rs), which is the real limit. */
const REACTION_COOLDOWN_MS = 1200;

const REACTIONS: Record<ReactionKind, { emoji: string; label: string }> = {
  applause: { emoji: '👏', label: 'Nice!' },
  fire: { emoji: '🔥', label: 'On fire!' },
  laugh: { emoji: '😂', label: 'Haha' },
  shock: { emoji: '😱', label: 'Whoa!' },
  crown: { emoji: '👑', label: 'King' },
  coffee: { emoji: '☕', label: 'Qahwa' },
  good_luck: { emoji: '🤝', label: 'Good luck' },
  tonj_taunt: { emoji: '⚡', label: 'Tonj!' },
};

interface ReactionOverlayProps {
  reactions: ReactionEvent[];
  myIndex: number;
  connected: boolean;
  onReact: (kind: ReactionKind) => void;
}

function BurstPill({ reaction, mine, stackIndex }: { reaction: ReactionEvent; mine: boolean; stackIndex: number }) {
  const meta = REACTIONS[reaction.kind];
  const style = { '--burst-tilt': `${stackIndex % 2 === 0 ? -3 : 3}deg` } as CSSProperties;
  return (
    <div className={`reaction-burst ${mine ? 'reaction-burst-mine' : 'reaction-burst-opponent'}`} style={style}>
      <span className="reaction-burst-emoji" aria-hidden="true">
        {meta.emoji}
      </span>
      <span className="reaction-burst-text">
        <span className="reaction-burst-name">{mine ? 'You' : reaction.sender_name}</span>
        <span className="reaction-burst-label">{meta.label}</span>
      </span>
    </div>
  );
}

function useCooldown(): [boolean, () => void] {
  const [coolingDown, setCoolingDown] = useState(false);
  const timerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(
    () => () => {
      if (timerRef.current !== null) clearTimeout(timerRef.current);
    },
    [],
  );

  const start = useCallback(() => {
    setCoolingDown(true);
    if (timerRef.current !== null) clearTimeout(timerRef.current);
    timerRef.current = setTimeout(() => {
      timerRef.current = null;
      setCoolingDown(false);
    }, REACTION_COOLDOWN_MS);
  }, []);

  return [coolingDown, start];
}

/** Emote trigger + palette (bottom-right) and floating bursts for every reaction at the table. */
export function ReactionOverlay({ reactions, myIndex, connected, onReact }: ReactionOverlayProps) {
  const [open, setOpen] = useState(false);
  const [coolingDown, startCooldown] = useCooldown();
  const rootRef = useRef<HTMLDivElement>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);

  const closePalette = useCallback(() => setOpen(false), []);
  useDismissOnOutsidePointer(rootRef, open, closePalette);

  const react = (kind: ReactionKind) => {
    if (coolingDown || !connected) return;
    onReact(kind);
    startCooldown();
  };

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.key === 'Escape' && open) {
      event.stopPropagation();
      setOpen(false);
      triggerRef.current?.focus();
    }
  };

  const opponentBursts = reactions.filter((r) => r.sender_seat !== myIndex);
  const myBursts = reactions.filter((r) => r.sender_seat === myIndex);
  const cooldownStyle = { '--reaction-cooldown': `${REACTION_COOLDOWN_MS}ms` } as CSSProperties;

  return (
    <>
      <div className="reaction-lane reaction-lane-opponent" role="status" aria-live="polite">
        {opponentBursts.map((r, i) => (
          <BurstPill key={r.id} reaction={r} mine={false} stackIndex={i} />
        ))}
      </div>
      <div className={`reaction-lane reaction-lane-mine ${open ? 'reaction-lane-mine-raised' : ''}`} aria-hidden="true">
        {myBursts.map((r, i) => (
          <BurstPill key={r.id} reaction={r} mine stackIndex={i} />
        ))}
      </div>

      <div
        className={`reaction-dock ${coolingDown ? 'reaction-dock-cooling' : ''}`}
        ref={rootRef}
        onKeyDown={onKeyDown}
        style={cooldownStyle}
      >
        {open && (
          <div className="reaction-palette" role="group" aria-label="Quick reactions">
            {REACTION_KINDS.map((kind) => (
              <button
                key={kind}
                type="button"
                className="reaction-option"
                onClick={() => react(kind)}
                disabled={!connected}
                aria-disabled={coolingDown}
                title={REACTIONS[kind].label}
              >
                <span className="reaction-option-emoji" aria-hidden="true">
                  {REACTIONS[kind].emoji}
                </span>
                <span className="reaction-option-label">{REACTIONS[kind].label}</span>
              </button>
            ))}
          </div>
        )}
        <button
          ref={triggerRef}
          type="button"
          className="reaction-trigger"
          aria-expanded={open}
          aria-label={open ? 'Close quick reactions' : 'Open quick reactions'}
          title="Quick reactions"
          onClick={() => setOpen((v) => !v)}
        >
          <span className="reaction-trigger-emoji" aria-hidden="true">
            {open ? '✕' : '😊'}
          </span>
          <span className="reaction-trigger-label">React</span>
        </button>
      </div>
    </>
  );
}
