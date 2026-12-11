import { useEffect, useRef } from 'react';
import { DEBUG_STORAGE_KEY, isDebugLoggingEnabled } from '@/engine/stateDiff';

interface EventsLogProps {
  events: string[];
}

/** Developer-only connection log. Rendered in dev builds or when state debugging is switched on. */
export function EventsLog({ events }: EventsLogProps) {
  const dockRef = useRef<HTMLDetailsElement>(null);
  const logRef = useRef<HTMLPreElement>(null);

  useEffect(() => {
    const el = logRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [events]);

  useEffect(() => {
    const onPointerDown = (e: PointerEvent) => {
      const dock = dockRef.current;
      if (dock?.open && e.target instanceof Node && !dock.contains(e.target)) {
        dock.open = false;
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && dockRef.current?.open) {
        dockRef.current.open = false;
      }
    };
    document.addEventListener('pointerdown', onPointerDown);
    document.addEventListener('keydown', onKeyDown);
    return () => {
      document.removeEventListener('pointerdown', onPointerDown);
      document.removeEventListener('keydown', onKeyDown);
    };
  }, []);

  return (
    <details ref={dockRef} className="events-log-dock">
      <summary className="events-log-summary">
        <span className="events-log-dot" aria-hidden="true" />
        <span>Events ({events.length})</span>
      </summary>
      <div className="events-log-drawer">
        <label className="events-log-toggle">
          <input
            type="checkbox"
            defaultChecked={isDebugLoggingEnabled()}
            onChange={(e) => {
              if (e.target.checked) {
                sessionStorage.setItem(DEBUG_STORAGE_KEY, '1');
              } else {
                sessionStorage.removeItem(DEBUG_STORAGE_KEY);
              }
            }}
          />
          <span>Debug state (console logs messages, movements &amp; reverts)</span>
        </label>
        <pre ref={logRef} className="events-log-pre">
          {events.join('\n') || '(no events yet)'}
        </pre>
      </div>
    </details>
  );
}
