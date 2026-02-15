import { useEffect, useRef, useState } from 'react';

export interface WsMessage {
  kind: string;
  payload: unknown;
}

export function useMatchSocket(matchId: string | null) {
  const [matchState, setMatchState] = useState<unknown>(null);
  const [guestId, setGuestId] = useState<string | null>(null);
  const [events, setEvents] = useState<string[]>([]);
  const [connected, setConnected] = useState(false);
  const [tonjTrigger, setTonjTrigger] = useState(0);
  const wsRef = useRef<WebSocket | null>(null);
  const guestIdRef = useRef<string | null>(null);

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

  useEffect(() => {
    if (!matchId) return;

    let mounted = true;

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
          if (msg.kind === 'match_state') setMatchState(msg.payload);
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
      wsRef.current?.close();
      wsRef.current = null;
    };
  }, [matchId]);

  return { matchState, guestId, events, connected, tonjTrigger, send, log };
}
