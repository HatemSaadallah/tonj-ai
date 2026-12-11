import { useCallback, useEffect, useRef, useState } from 'react';
import { errorMessage, getGuest } from '@/services/api';
import { parseServerMessage } from '@/engine/types';
import type {
  ChatMessage,
  ClientMessage,
  GameEvent,
  Move,
  ReactionEvent,
  ReactionKind,
  ServerMessage,
  ViewerGameState,
} from '@/engine/types';
import { playCardFlip, playUiClick } from '@/services/sounds';
import { isDebugLoggingEnabled, logStateDiff } from '@/engine/stateDiff';

const HEARTBEAT_MS = 25_000;
const MAX_RECONNECT_ATTEMPTS = 8;
const RECONNECT_BASE_MS = 500;
const RECONNECT_MAX_MS = 15_000;
const EVENT_LOG_LIMIT = 100;
/** Matches the server's `CHAT_HISTORY_LIMIT`, so a reconnect replays exactly what was on screen. */
const CHAT_LIMIT = 50;
/** How long a reaction burst stays on screen; matches the CSS exit animation. */
const REACTION_LIFETIME_MS = 2600;
/** Closes that mean "don't come back": normal closure and policy violation (not a player, bad match). */
const FINAL_CLOSE_CODES = new Set([1000, 1008]);

/** Called with the previous and next state before React re-renders, so animations can start from the old DOM. */
export type OnBeforeStateUpdate = (
  prevState: ViewerGameState | null,
  nextState: ViewerGameState,
  event: GameEvent | null,
) => void;

export interface MatchSocket {
  matchState: ViewerGameState | null;
  events: string[];
  connected: boolean;
  lastError: string | null;
  clearError: () => void;
  sendMove: (move: Move) => void;
  resign: () => void;
  chatMessages: ChatMessage[];
  activeReactions: ReactionEvent[];
  sendChat: (text: string) => void;
  sendReaction: (kind: ReactionKind) => void;
}

/** Add a chat line unless it is already present, keeping the newest `CHAT_LIMIT`. */
function appendChat(prev: ChatMessage[], message: ChatMessage): ChatMessage[] {
  if (prev.some((m) => m.id === message.id)) return prev;
  return [...prev, message].slice(-CHAT_LIMIT);
}

function wsBaseUrl(): string {
  const configured = import.meta.env.VITE_WS_URL;
  if (configured) return configured.replace(/\/$/, '');
  const scheme = window.location.protocol === 'https:' ? 'wss' : 'ws';
  return `${scheme}://${window.location.host}`;
}

function debugLog(...args: unknown[]): void {
  if (isDebugLoggingEnabled()) console.debug('[WS]', ...args);
}

export function useMatchSocket(
  matchId: string | null,
  options?: { onBeforeStateUpdate?: OnBeforeStateUpdate },
): MatchSocket {
  const [matchState, setMatchState] = useState<ViewerGameState | null>(null);
  const [events, setEvents] = useState<string[]>([]);
  const [connected, setConnected] = useState(false);
  const [lastError, setLastError] = useState<string | null>(null);
  const [chatMessages, setChatMessages] = useState<ChatMessage[]>([]);
  const [activeReactions, setActiveReactions] = useState<ReactionEvent[]>([]);

  // Reset per-match state during render (not in an effect) so a new match never flashes the old board.
  const [trackedMatchId, setTrackedMatchId] = useState(matchId);
  if (trackedMatchId !== matchId) {
    setTrackedMatchId(matchId);
    setMatchState(null);
    setLastError(null);
    setConnected(false);
    setEvents([]);
    setChatMessages([]);
    setActiveReactions([]);
  }

  const wsRef = useRef<WebSocket | null>(null);
  const stateRef = useRef<ViewerGameState | null>(null);
  const versionRef = useRef(0);
  const optionsRef = useRef(options);

  useEffect(() => {
    optionsRef.current = options;
  });

  useEffect(() => {
    stateRef.current = null;
    versionRef.current = 0;
    if (!matchId) return;

    let disposed = false;
    let socket: WebSocket | null = null;
    let attempts = 0;
    let hasGuestSession = false;
    let reconnectTimer: ReturnType<typeof setTimeout> | null = null;
    let heartbeatTimer: ReturnType<typeof setInterval> | null = null;
    const reactionTimers = new Set<ReturnType<typeof setTimeout>>();

    const isFromOpponent = (seat: number) => {
      const mySeat = stateRef.current?.viewer_index;
      return mySeat !== undefined && seat !== mySeat;
    };

    const showReaction = (reaction: ReactionEvent) => {
      setActiveReactions((prev) => (prev.some((r) => r.id === reaction.id) ? prev : [...prev, reaction]));
      const timer = setTimeout(() => {
        reactionTimers.delete(timer);
        setActiveReactions((prev) => prev.filter((r) => r.id !== reaction.id));
      }, REACTION_LIFETIME_MS);
      reactionTimers.add(timer);
    };

    const appendLog = (line: string) => {
      setEvents((prev) => [...prev.slice(-(EVENT_LOG_LIMIT - 1)), line]);
    };

    const stopHeartbeat = () => {
      if (heartbeatTimer !== null) {
        clearInterval(heartbeatTimer);
        heartbeatTimer = null;
      }
    };

    const applyState = (
      next: ViewerGameState,
      event: GameEvent | null,
      version: number,
      kind: 'match_state' | 'match_update',
    ) => {
      logStateDiff(stateRef.current, next, version, kind);
      optionsRef.current?.onBeforeStateUpdate?.(stateRef.current, next, event);
      stateRef.current = next;
      setMatchState(next);
    };

    const handleMessage = (msg: ServerMessage) => {
      switch (msg.kind) {
        case 'match_state':
          // A full snapshot restarts version tracking (e.g. after a reconnect).
          versionRef.current = 0;
          applyState(msg.payload, null, 0, 'match_state');
          return;
        case 'match_update': {
          const { state, version } = msg.payload;
          if (version < versionRef.current) {
            logStateDiff(stateRef.current, state, version, 'skip');
            return;
          }
          versionRef.current = version;
          applyState(state, state.last_event, version, 'match_update');
          return;
        }
        case 'error':
          setLastError(msg.payload.reason);
          appendLog(`[error] ${msg.payload.reason}`);
          return;
        case 'pong':
          return;
        case 'chat_history':
          setChatMessages(msg.payload.messages.slice(-CHAT_LIMIT));
          return;
        case 'chat_message':
          setChatMessages((prev) => appendChat(prev, msg.payload));
          if (isFromOpponent(msg.payload.sender_seat)) playUiClick();
          return;
        case 'reaction':
          showReaction(msg.payload);
          if (isFromOpponent(msg.payload.sender_seat)) {
            playCardFlip();
          } else {
            playUiClick();
          }
          return;
      }
    };

    const scheduleReconnect = () => {
      if (attempts >= MAX_RECONNECT_ATTEMPTS) {
        setLastError('Connection lost. Refresh the page to try again.');
        return;
      }
      const delay = Math.min(RECONNECT_BASE_MS * 2 ** attempts, RECONNECT_MAX_MS);
      attempts += 1;
      appendLog(`[ws] reconnecting in ${delay}ms (attempt ${attempts}/${MAX_RECONNECT_ATTEMPTS})`);
      reconnectTimer = setTimeout(() => {
        reconnectTimer = null;
        void connect();
      }, delay);
    };

    const handleFrame = (evt: MessageEvent) => {
      if (disposed) return;
      if (typeof evt.data !== 'string') {
        appendLog('[ws] ignored binary frame');
        return;
      }
      let raw: unknown;
      try {
        raw = JSON.parse(evt.data);
      } catch {
        appendLog('[ws] ignored unparseable frame');
        return;
      }
      const msg = parseServerMessage(raw);
      if (!msg) {
        appendLog('[ws] ignored unknown message');
        return;
      }
      debugLog('recv', msg.kind, msg.payload);
      if (msg.kind !== 'pong' && msg.kind !== 'reaction') appendLog(`[ws] recv ${msg.kind}`);
      handleMessage(msg);
    };

    const connect = async () => {
      // Make sure the session/guest cookie exists before the upgrade request carries it.
      try {
        if (!hasGuestSession) await getGuest();
        hasGuestSession = true;
      } catch (err) {
        if (!disposed) appendLog(`[bootstrap] guest session failed: ${errorMessage(err, String(err))}`);
      }
      // StrictMode (and fast navigation) may have unmounted us while the request was in flight.
      if (disposed) return;

      const ws = new WebSocket(`${wsBaseUrl()}/ws/matches/${encodeURIComponent(matchId)}`);
      socket = ws;
      wsRef.current = ws;

      ws.onopen = () => {
        if (disposed) return;
        attempts = 0;
        setConnected(true);
        appendLog('[ws] connected');
        stopHeartbeat();
        heartbeatTimer = setInterval(() => {
          if (ws.readyState === WebSocket.OPEN) {
            ws.send(JSON.stringify({ kind: 'ping', payload: {} } satisfies ClientMessage));
          }
        }, HEARTBEAT_MS);
      };
      ws.onerror = () => {
        if (!disposed) appendLog('[ws] error');
      };
      ws.onclose = (ev) => {
        stopHeartbeat();
        if (wsRef.current === ws) wsRef.current = null;
        if (disposed) return;
        setConnected(false);
        appendLog(`[ws] closed code=${ev.code}${ev.reason ? ` reason=${ev.reason}` : ''}`);
        if (FINAL_CLOSE_CODES.has(ev.code)) {
          if (ev.code === 1008) setLastError(ev.reason || 'The server refused this match connection.');
          return;
        }
        scheduleReconnect();
      };
      ws.onmessage = handleFrame;
    };

    void connect();

    return () => {
      disposed = true;
      if (reconnectTimer !== null) clearTimeout(reconnectTimer);
      reactionTimers.forEach(clearTimeout);
      reactionTimers.clear();
      stopHeartbeat();
      socket?.close();
      if (wsRef.current === socket) wsRef.current = null;
    };
  }, [matchId]);

  const send = useCallback((message: ClientMessage) => {
    const ws = wsRef.current;
    if (ws?.readyState !== WebSocket.OPEN) {
      setLastError('Not connected: your action was not sent. Reconnecting…');
      return;
    }
    debugLog('send', message.kind, message.payload);
    ws.send(JSON.stringify(message));
  }, []);

  const sendMove = useCallback((move: Move) => send({ kind: 'play_move', payload: move }), [send]);
  const resign = useCallback(() => send({ kind: 'resign', payload: {} }), [send]);
  const clearError = useCallback(() => setLastError(null), []);
  const sendChat = useCallback(
    (text: string) => {
      const trimmed = text.trim();
      if (trimmed) send({ kind: 'chat_message', payload: { text: trimmed } });
    },
    [send],
  );
  const sendReaction = useCallback((kind: ReactionKind) => send({ kind: 'reaction', payload: { kind } }), [send]);

  return {
    matchState,
    events,
    connected,
    lastError,
    clearError,
    sendMove,
    resign,
    chatMessages,
    activeReactions,
    sendChat,
    sendReaction,
  };
}
