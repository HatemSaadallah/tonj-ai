import { useEffect, useRef, useState } from 'react';
import { logStateDiff } from './state-diff';

export interface WsMessage {
  kind: string;
  payload: unknown;
}

export type OnBeforeStateUpdate = (
  prevState: unknown,
  nextState: unknown,
  guestId: string | null,
) => void;

export function useMatchSocket(
  matchId: string | null,
  options?: { onBeforeStateUpdate?: OnBeforeStateUpdate },
) {
  const [matchState, setMatchState] = useState<unknown>(null);
  const stateVersionRef = useRef<number>(0);
  const stateRef = useRef<unknown>(null);
  const [guestId, setGuestId] = useState<string | null>(null);
  const [events, setEvents] = useState<string[]>([]);
  const [connected, setConnected] = useState(false);
  const [tonjTrigger, setTonjTrigger] = useState(0);
  const wsRef = useRef<WebSocket | null>(null);
  const guestIdRef = useRef<string | null>(null);
  const optionsRef = useRef(options);
  const pendingUpdateRef = useRef<{ state: unknown; event?: unknown; version: number } | null>(null);
  const flushTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const BATCH_MS = 0;

  const flushPendingUpdate = () => {
    flushTimerRef.current = null;
    const p = pendingUpdateRef.current;
    pendingUpdateRef.current = null;
    if (p == null || p.state == null || !mountedRef.current) return;
    const next = p.state;
    const version = p.version;
    if (version >= stateVersionRef.current) {
      stateVersionRef.current = version;
      logStateDiff(stateRef.current, next, version, 'match_update');
      optionsRef.current?.onBeforeStateUpdate?.(stateRef.current, next, guestIdRef.current);
      setMatchState(next);
    }
    if (p.event && typeof p.event === 'object' && 'Tonj' in (p.event as object)) {
      setTonjTrigger((t) => t + 1);
    }
  };

  const scheduleBatchFlush = () => {
    if (flushTimerRef.current) clearTimeout(flushTimerRef.current);
    flushTimerRef.current = setTimeout(flushPendingUpdate, BATCH_MS);
  };

  const log = (msg: string) => {
    setEvents((prev) => [...prev.slice(-98), msg]);
  };

  const send = (kind: string, payload: unknown) => {
    const ws = wsRef.current;
    if (ws?.readyState === WebSocket.OPEN) {
      const msg = JSON.stringify({ kind, payload });
      console.log('[WS SEND]', kind, payload, msg);
      ws.send(msg);
    } else {
      console.warn('[WS SEND] not open, readyState=', ws?.readyState);
    }
  };

  const mountedRef = useRef(true);

  useEffect(() => {
    stateRef.current = matchState;
  }, [matchState]);

  useEffect(() => {
    optionsRef.current = options;
  }, [options]);

  useEffect(() => {
    if (!matchId) return;

    let mounted = true;
    mountedRef.current = true;

    const run = async () => {
      try {
        const res = await fetch('/api/guest', { credentials: 'include' });
        const data = await res.json();
        if (mounted) {
          guestIdRef.current = data.guest_id || '';
          setGuestId(data.guest_id || null);
        }
      } catch {
        if (mounted) log('[bootstrap] guest error');
      }

      const base = import.meta.env.VITE_WS_URL;
      const wsBase = base
        ? base.replace(/\/$/, '')
        : `${window.location.protocol === 'https:' ? 'wss' : 'ws'}://${window.location.host}`;
      const qs = guestIdRef.current ? `?guest_id=${guestIdRef.current}` : '';
      const wsUrl = `${wsBase}/ws/matches/${matchId}${qs}`;
      const ws = new WebSocket(wsUrl);
      wsRef.current = ws;

      ws.onopen = () => mounted && (setConnected(true), log('[ws] connected'));
      ws.onerror = () => mounted && log('[ws] error');
      ws.onclose = (ev) => mounted && log(`[ws] closed code=${ev.code}`);

      ws.onmessage = (evt) => {
        if (!mounted) return;
        try {
          const msg: WsMessage = JSON.parse(evt.data);
          log(`[ws] recv kind=${msg.kind}`);
          console.log('[WS RECV]', msg.kind, msg.payload);
          if (msg.kind === 'match_state') {
            pendingUpdateRef.current = null;
            if (flushTimerRef.current) {
              clearTimeout(flushTimerRef.current);
              flushTimerRef.current = null;
            }
            const next = msg.payload;
            logStateDiff(stateRef.current, next, 0, 'match_state');
            optionsRef.current?.onBeforeStateUpdate?.(stateRef.current, next, guestIdRef.current);
            setMatchState(next);
            stateVersionRef.current = 0; // reset so next match_update (version >= 1) will apply
          }
          if (msg.kind === 'match_update' && msg.payload && typeof msg.payload === 'object') {
            const p = msg.payload as { state?: unknown; event?: unknown; version?: number };
            const next = p.state;
            const version = typeof p.version === 'number' ? p.version : 0;
            if (next != null && version >= stateVersionRef.current) {
              pendingUpdateRef.current = { state: next, event: p.event, version };
              scheduleBatchFlush();
            } else if (next != null && version < stateVersionRef.current) {
              logStateDiff(stateRef.current, next, version, 'skip');
            }
          }
          if (msg.kind === 'match_event' && msg.payload && typeof msg.payload === 'object' && 'Tonj' in msg.payload) {
            setTonjTrigger((t) => t + 1);
          }
          if (msg.kind === 'error') {
            console.error('[WS ERROR]', msg.payload);
            log(`[error] ${JSON.stringify(msg.payload)}`);
          }
        } catch {
          console.error('[WS RECV] parse error', evt.data);
          log('[parse] error');
        }
      };
    };

    run();
    return () => {
      mounted = false;
      mountedRef.current = false;
      if (flushTimerRef.current) {
        clearTimeout(flushTimerRef.current);
        flushTimerRef.current = null;
      }
      pendingUpdateRef.current = null;
      wsRef.current?.close();
      wsRef.current = null;
    };
    // options/scheduleBatchFlush are stable via refs; reconnect only when matchId changes
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [matchId]);

  return { matchState, guestId, events, connected, tonjTrigger, send, log };
}
