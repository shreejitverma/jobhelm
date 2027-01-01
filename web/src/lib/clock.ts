import { useSyncExternalStore } from "react";

const MINUTE_MS = 60_000;

/** Calls back when the window gets the focus or comes into view again. Returns how to stop. */
export function onReturn(listener: () => void): () => void {
  const seen = () => {
    if (document.visibilityState === "visible") listener();
  };
  window.addEventListener("focus", listener);
  document.addEventListener("visibilitychange", seen);
  return () => {
    window.removeEventListener("focus", listener);
    document.removeEventListener("visibilitychange", seen);
  };
}

/**
 * Draws its component again every minute, and at once when the window is used again, so that a page
 * that stays open shows the right day and how long ago things were.
 */
export function useClock(): void {
  useSyncExternalStore(
    (listener) => {
      const timer = setInterval(listener, MINUTE_MS / 2);
      const stop = onReturn(listener);
      return () => {
        clearInterval(timer);
        stop();
      };
    },
    () => Math.floor(Date.now() / MINUTE_MS),
  );
}
