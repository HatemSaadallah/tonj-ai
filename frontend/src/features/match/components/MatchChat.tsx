import { useEffect, useId, useRef, useState } from 'react';
import type { FormEvent, KeyboardEvent } from 'react';
import type { ChatMessage } from '@/engine/types';

/** Mirrors `CHAT_MAX_CHARS` in src/app/chat.rs. */
const CHAT_MAX_CHARS = 240;
const QUICK_CHATS = ['Good luck!', 'Nice play!', 'GG!'] as const;
const UNREAD_BADGE_MAX = 9;

interface MatchChatProps {
  messages: ChatMessage[];
  myIndex: number;
  opponentName: string;
  connected: boolean;
  onSend: (text: string) => void;
}

function formatClock(ms: number): string {
  return new Date(ms).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
}

function ChatIcon() {
  return (
    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" aria-hidden="true">
      <path
        d="M4.5 6.5C4.5 5.4 5.4 4.5 6.5 4.5H17.5C18.6 4.5 19.5 5.4 19.5 6.5V14C19.5 15.1 18.6 16 17.5 16H10L6 19.5V16H6.5C5.4 16 4.5 15.1 4.5 14V6.5Z"
        stroke="currentColor"
        strokeWidth="1.8"
        strokeLinejoin="round"
      />
    </svg>
  );
}

function ChatBubble({ message, mine }: { message: ChatMessage; mine: boolean }) {
  return (
    <li className={`chat-bubble-row ${mine ? 'chat-bubble-row-mine' : 'chat-bubble-row-opponent'}`}>
      <span className="chat-bubble-meta">
        <span className="chat-bubble-sender">{mine ? 'You' : message.sender_name}</span>
        <time dateTime={new Date(message.sent_at_ms).toISOString()}>{formatClock(message.sent_at_ms)}</time>
      </span>
      <p className="chat-bubble">{message.text}</p>
    </li>
  );
}

/** HUD chat pill with an unread badge, opening a fixed right-side drawer over the table. */
export function MatchChat({ messages, myIndex, opponentName, connected, onSend }: MatchChatProps) {
  const [open, setOpen] = useState(false);
  const [draft, setDraft] = useState('');
  // Newest opponent message time the player has seen with the drawer open.
  const [seenUntilMs, setSeenUntilMs] = useState(0);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLOListElement>(null);
  const drawerId = useId();
  const inputId = useId();

  const opponentMessages = messages.filter((m) => m.sender_seat !== myIndex);
  const latestOpponentMs = opponentMessages.reduce((latest, m) => Math.max(latest, m.sent_at_ms), 0);
  if (open && latestOpponentMs > seenUntilMs) {
    setSeenUntilMs(latestOpponentMs);
  }
  const unread = open ? 0 : opponentMessages.filter((m) => m.sent_at_ms > seenUntilMs).length;
  const badge = unread > UNREAD_BADGE_MAX ? `${UNREAD_BADGE_MAX}+` : String(unread);

  useEffect(() => {
    if (open) inputRef.current?.focus();
  }, [open]);

  // Keep the newest message in view whenever the drawer opens or a message arrives.
  useEffect(() => {
    const list = listRef.current;
    if (open && list) list.scrollTop = list.scrollHeight;
  }, [open, messages]);

  const close = () => {
    setOpen(false);
    triggerRef.current?.focus();
  };

  // The input's maxLength caps length; the socket hook trims and the server cleans the rest.
  const send = (text: string): boolean => {
    if (!text.trim() || !connected) return false;
    onSend(text);
    return true;
  };

  const onSubmit = (event: FormEvent) => {
    event.preventDefault();
    if (send(draft)) setDraft('');
  };

  const onDrawerKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    if (event.key === 'Escape') {
      event.stopPropagation();
      close();
    }
  };

  const triggerLabel = unread > 0 ? `Open table chat, ${unread} unread` : open ? 'Close table chat' : 'Open table chat';

  return (
    <>
      <button
        ref={triggerRef}
        type="button"
        className={`hud-pill chat-trigger ${open ? 'chat-trigger-open' : ''}`}
        aria-expanded={open}
        aria-controls={drawerId}
        aria-label={triggerLabel}
        title="Table chat"
        onClick={() => (open ? close() : setOpen(true))}
      >
        <ChatIcon />
        <span className="hud-btn-label">Chat</span>
        {unread > 0 && (
          <span className="chat-unread-badge" aria-hidden="true">
            {badge}
          </span>
        )}
      </button>

      <aside
        id={drawerId}
        className={`chat-drawer ${open ? 'chat-drawer-open' : ''}`}
        role="dialog"
        aria-modal="false"
        aria-label="Table chat"
        inert={!open}
        onKeyDown={onDrawerKeyDown}
      >
        <header className="chat-drawer-header">
          <div>
            <p className="chat-drawer-title">Table Chat</p>
            <p className="chat-drawer-sub">with {opponentName}</p>
          </div>
          <button type="button" className="parlour-alert-close chat-drawer-close" onClick={close} aria-label="Close chat">
            ×
          </button>
        </header>

        <ol className="chat-log" ref={listRef} role="log" aria-live="polite" aria-relevant="additions">
          {messages.length === 0 ? (
            <li className="chat-empty">No messages yet. Say salam to your rival.</li>
          ) : (
            messages.map((m) => <ChatBubble key={m.id} message={m} mine={m.sender_seat === myIndex} />)
          )}
        </ol>

        <div className="chat-quick-row" role="group" aria-label="Quick messages">
          {QUICK_CHATS.map((text) => (
            <button key={text} type="button" className="chat-quick-chip" onClick={() => send(text)} disabled={!connected}>
              {text}
            </button>
          ))}
        </div>

        <form className="chat-compose" onSubmit={onSubmit}>
          <label htmlFor={inputId} className="sr-only">
            Message
          </label>
          <input
            ref={inputRef}
            id={inputId}
            className="chat-input"
            type="text"
            value={draft}
            maxLength={CHAT_MAX_CHARS}
            onChange={(e) => setDraft(e.target.value)}
            placeholder={connected ? 'Type a message…' : 'Reconnecting…'}
            autoComplete="off"
            enterKeyHint="send"
          />
          <span className={`chat-counter ${draft.length > CHAT_MAX_CHARS - 20 ? 'chat-counter-warn' : ''}`} aria-hidden="true">
            {CHAT_MAX_CHARS - draft.length}
          </span>
          <button type="submit" className="chat-send" disabled={!connected || !draft.trim()}>
            Send
          </button>
        </form>
      </aside>
    </>
  );
}
