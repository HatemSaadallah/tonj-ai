import { useEffect, useRef } from 'react';
import { DEBUG_STORAGE_KEY, isDebugLoggingEnabled } from '../../state-diff';

interface EventsLogProps {
  events: string[];
}

/** Developer-only connection log. Rendered in dev builds or when state debugging is switched on. */
export function EventsLog({ events }: EventsLogProps) {
  const logRef = useRef<HTMLPreElement>(null);

  useEffect(() => {
    const el = logRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [events]);

  return (
    <details className="rounded-lg panel p-4">
      <summary className="text-sm text-slate-400 cursor-pointer">Events log (debug)</summary>
      <label className="flex items-center gap-2 mt-2 text-xs text-slate-400 cursor-pointer">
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
        Debug state (logs messages, card movements &amp; reverts to the console)
      </label>
      <pre ref={logRef} className="text-xs text-slate-300 mt-2 max-h-32 overflow-auto">
        {events.join('\n') || '(no events yet)'}
      </pre>
    </details>
  );
}
