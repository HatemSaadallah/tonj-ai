import { useCallback, useEffect, useId, useRef, useState, useSyncExternalStore } from 'react';
import type { KeyboardEvent } from 'react';
import { saveTheme } from '@/services/api';
import type { PlayerTheme } from '@/engine/types';
import { THEMES, applyTheme, currentTheme, subscribeTheme } from '@/services/theme';
import type { ThemeMeta } from '@/services/theme';
import { playUiClick } from '@/services/sounds';
import { useDismissOnOutsidePointer } from '@/shared/hooks/useDismissOnOutsidePointer';

/** Arrow-key browsing applies themes instantly; only the one the player settles on is saved. */
const SAVE_DEBOUNCE_MS = 400;

interface ThemePickerProps {
  /** HUD variant: shorter trigger whose label hides on narrow screens. */
  variant?: 'nav' | 'hud';
}

function SwatchStack({ swatches }: { swatches: ThemeMeta['swatches'] }) {
  const [felt, accent, deck] = swatches;
  return (
    <span className="theme-swatch-stack" aria-hidden="true">
      <span className="theme-swatch theme-swatch-felt" style={{ background: felt }} />
      <span className="theme-swatch theme-swatch-accent" style={{ background: accent }} />
      <span className="theme-swatch theme-swatch-deck" style={{ background: deck }} />
    </span>
  );
}

function CheckIcon() {
  return (
    <svg width="12" height="12" viewBox="0 0 24 24" fill="none" aria-hidden="true">
      <path d="M5 12.5L10 17.5L19 7" stroke="currentColor" strokeWidth="2.6" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

function wrapIndex(index: number): number {
  return (index + THEMES.length) % THEMES.length;
}

/** Felt-and-brass swatch popover that applies a theme instantly and saves it to the profile. */
export function ThemePicker({ variant = 'nav' }: ThemePickerProps) {
  const theme = useSyncExternalStore(subscribeTheme, currentTheme);
  const [open, setOpen] = useState(false);
  const [syncFailed, setSyncFailed] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const optionRefs = useRef<(HTMLButtonElement | null)[]>([]);
  const saveSeq = useRef(0);
  const pendingSave = useRef<{ timer: ReturnType<typeof setTimeout>; theme: PlayerTheme } | null>(null);
  const popoverId = useId();
  const active = THEMES.find((t) => t.id === theme) ?? THEMES[0];

  const close = useCallback((restoreFocus: boolean) => {
    setOpen(false);
    if (restoreFocus) triggerRef.current?.focus();
  }, []);

  // Focus the active swatch when the popover opens, so arrow keys work straight away.
  useEffect(() => {
    if (!open) return;
    const activeIndex = THEMES.findIndex((t) => t.id === currentTheme());
    optionRefs.current[Math.max(activeIndex, 0)]?.focus();
  }, [open]);

  const dismiss = useCallback(() => close(false), [close]);
  useDismissOnOutsidePointer(rootRef, open, dismiss);

  const persist = useCallback((next: PlayerTheme) => {
    pendingSave.current = null;
    const seq = ++saveSeq.current;
    saveTheme(next).catch(() => {
      // Only the latest choice decides whether the "not synced" note shows.
      if (seq === saveSeq.current) setSyncFailed(true);
    });
  }, []);

  // Leaving the page mid-debounce still saves the last choice.
  useEffect(
    () => () => {
      const pending = pendingSave.current;
      if (!pending) return;
      clearTimeout(pending.timer);
      persist(pending.theme);
    },
    [persist],
  );

  const choose = (next: PlayerTheme) => {
    if (next === theme) return;
    playUiClick();
    applyTheme(next);
    setSyncFailed(false);
    if (pendingSave.current) clearTimeout(pendingSave.current.timer);
    pendingSave.current = { timer: setTimeout(() => persist(next), SAVE_DEBOUNCE_MS), theme: next };
  };

  const onOptionKeyDown = (event: KeyboardEvent<HTMLButtonElement>, index: number) => {
    const moves: Record<string, number> = {
      ArrowDown: index + 1,
      ArrowRight: index + 1,
      ArrowUp: index - 1,
      ArrowLeft: index - 1,
      Home: 0,
      End: THEMES.length - 1,
    };
    const target = moves[event.key];
    if (target === undefined) return;
    event.preventDefault();
    const nextIndex = wrapIndex(target);
    optionRefs.current[nextIndex]?.focus();
    choose(THEMES[nextIndex].id);
  };

  const onRootKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.key === 'Escape' && open) {
      event.stopPropagation();
      close(true);
    }
  };

  return (
    <div className={`theme-picker theme-picker-${variant}`} ref={rootRef} onKeyDown={onRootKeyDown}>
      <button
        ref={triggerRef}
        type="button"
        className={variant === 'hud' ? 'hud-pill theme-picker-trigger' : 'parlour-pill theme-picker-trigger'}
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-controls={open ? popoverId : undefined}
        aria-label={`Table theme: ${active.name}. Change theme`}
        title="Table theme"
        onClick={() => setOpen((v) => !v)}
      >
        <SwatchStack swatches={active.swatches} />
        <span className={variant === 'hud' ? 'hud-btn-label' : 'theme-picker-label'}>Theme</span>
      </button>

      {open && (
        <div id={popoverId} className="theme-popover" role="dialog" aria-label="Choose a table theme">
          <p className="theme-popover-title">Card Parlour</p>
          <div className="theme-options" role="radiogroup" aria-label="Table theme">
            {THEMES.map((option, index) => {
              const selected = option.id === theme;
              return (
                <button
                  key={option.id}
                  ref={(el) => {
                    optionRefs.current[index] = el;
                  }}
                  type="button"
                  role="radio"
                  aria-checked={selected}
                  tabIndex={selected ? 0 : -1}
                  className={`theme-option ${selected ? 'theme-option-active' : ''}`}
                  onClick={() => choose(option.id)}
                  onKeyDown={(event) => onOptionKeyDown(event, index)}
                >
                  <span
                    className="theme-option-preview"
                    style={{ background: `radial-gradient(circle at 35% 30%, ${option.swatches[0]}, #050505 130%)` }}
                    aria-hidden="true"
                  >
                    <span className="theme-option-rail" style={{ borderColor: option.swatches[1] }} />
                    <span className="theme-option-deck" style={{ background: option.swatches[2] }} />
                  </span>
                  <span className="theme-option-text">
                    <span className="theme-option-name">{option.name}</span>
                    <span className="theme-option-tagline">{option.tagline}</span>
                  </span>
                  <span className="theme-option-check" aria-hidden="true">
                    {selected && <CheckIcon />}
                  </span>
                </button>
              );
            })}
          </div>
          <p className="theme-popover-note" role="status">
            {syncFailed ? 'Saved on this device; profile sync failed.' : 'Saved to your profile.'}
          </p>
        </div>
      )}
    </div>
  );
}
