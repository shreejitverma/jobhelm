import { type RefObject, useLayoutEffect, useRef } from "react";

const CONTROL = "a[href], button:not(:disabled)";

/**
 * Keeps the place of someone who uses the keyboard when the row they are in goes away, such as an
 * action they marked as done. The focus moves to the row that took its place, or to the page when
 * the list is empty. Without this it would fall back to the top of the page.
 */
export function useRowFocus(): RefObject<HTMLUListElement | null> {
  const list = useRef<HTMLUListElement>(null);
  const last = useRef<{ row: Element; at: number }>(null);

  useLayoutEffect(() => {
    const element = list.current;
    if (!element) return undefined;
    const entered = (event: FocusEvent) => {
      const at = [...element.children].findIndex((row) => row.contains(event.target as Node));
      const row = element.children[at];
      last.current = row ? { row, at } : null;
    };
    const left = (event: FocusEvent) => {
      const to = event.relatedTarget;
      if (to instanceof Node && !element.contains(to)) last.current = null;
    };
    element.addEventListener("focusin", entered);
    element.addEventListener("focusout", left);
    return () => {
      element.removeEventListener("focusin", entered);
      element.removeEventListener("focusout", left);
      // The list goes with its last row. A new page moves the focus itself, after this.
      queueMicrotask(() => {
        if (last.current && !last.current.row.isConnected && isLost()) {
          document.getElementById("main")?.focus({ preventScroll: true });
        }
      });
    };
  }, []);

  // After every change to the rows.
  useLayoutEffect(() => {
    const before = last.current;
    if (!before || before.row.isConnected) return;
    last.current = null;
    if (!isLost()) return;
    const rows = list.current?.children;
    const row = rows?.[Math.min(before.at, rows.length - 1)];
    if (!(row instanceof HTMLElement)) return;
    (row.hasAttribute("tabindex") ? row : row.querySelector<HTMLElement>(CONTROL))?.focus();
  });

  return list;
}

/** True when nothing has the focus, so that taking it bothers nobody. */
function isLost(): boolean {
  return document.activeElement === null || document.activeElement === document.body;
}
