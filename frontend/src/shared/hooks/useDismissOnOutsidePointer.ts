import { useEffect } from 'react';
import type { RefObject } from 'react';

/** While `open`, a pointer press outside `rootRef` calls `onDismiss` (for popovers and palettes). */
export function useDismissOnOutsidePointer(
  rootRef: RefObject<HTMLElement | null>,
  open: boolean,
  onDismiss: () => void,
): void {
  useEffect(() => {
    if (!open) return;
    const onPointerDown = (event: PointerEvent) => {
      if (event.target instanceof Node && !rootRef.current?.contains(event.target)) onDismiss();
    };
    document.addEventListener('pointerdown', onPointerDown);
    return () => document.removeEventListener('pointerdown', onPointerDown);
  }, [rootRef, open, onDismiss]);
}
