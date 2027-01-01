import { useCallback, useEffect, useRef, useSyncExternalStore } from "react";

/**
 * What was typed and not saved yet. It is still there after looking at another page, and the browser
 * asks before the page closes with it. It is only ever in memory: it can be a password or a CV, so
 * it never goes to the browser's storage.
 */
type Kept = { value: unknown; asks: boolean };

const kept = new Map<string, Kept>();
/** Open forms with changes, which ask for themselves when they are closed. */
const forms = new Set<symbol>();
const listeners = new Set<() => void>();
let isAsking = false;

export function hasUnsaved(): boolean {
  return forms.size > 0 || [...kept.values()].some((each) => each.asks);
}

function askFirst(event: Event): void {
  event.preventDefault();
}

/** The browser keeps a page ready for Back only while nothing listens, so this comes and goes. */
function changed(): void {
  const asks = hasUnsaved();
  if (asks !== isAsking) {
    isAsking = asks;
    if (asks) window.addEventListener("beforeunload", askFirst);
    else window.removeEventListener("beforeunload", askFirst);
  }
  for (const listener of listeners) listener();
}

export function keptValue<T>(key: string): T | undefined {
  return kept.get(key)?.value as T | undefined;
}

export function keep(key: string, value: unknown, asks = true): void {
  kept.set(key, { value, asks });
  changed();
}

export function forget(key: string): void {
  kept.delete(key);
  changed();
}

/** Forgets what was saved, unless the user has typed something else in the meantime. */
export function forgetSaved(key: string, saved: unknown): void {
  if (kept.get(key)?.value === saved) forget(key);
}

/** Forgets everything whose key starts with these words and a space, when what it is about goes. */
export function forgetAllOf(start: string): void {
  for (const each of [...kept.keys()]) {
    if (each.startsWith(`${start} `)) kept.delete(each);
  }
  changed();
}

/** For when JobHelm has stopped and nothing can be saved any more. */
export function forgetAll(): void {
  kept.clear();
  forms.clear();
  changed();
}

const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

/**
 * State that outlives its page. It counts as unsaved while it differs from `initial`, or when `asks`
 * says so. Call `forget(key)` once it is saved.
 */
export function useKept<T>(
  key: string,
  initial: T,
  asks: (value: T) => boolean = () => true,
): [T, (next: T | ((now: T) => T)) => void] {
  const latest = useRef({ initial, asks });
  latest.current = { initial, asks };
  const entry = useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => kept.get(key),
  );
  const set = useCallback(
    (next: T | ((now: T) => T)) => {
      const before = kept.has(key) ? (keptValue<T>(key) as T) : latest.current.initial;
      const value = typeof next === "function" ? (next as (now: T) => T)(before) : next;
      if (same(value, latest.current.initial)) forget(key);
      else keep(key, value, latest.current.asks(value));
    },
    [key],
  );
  return [entry ? (entry.value as T) : initial, set];
}

/** Makes the browser ask before the page closes while a form that is open has changes. */
export function useAskBeforeClosing(hasChanges: boolean): void {
  useEffect(() => {
    if (!hasChanges) return undefined;
    const form = Symbol("form");
    forms.add(form);
    changed();
    return () => {
      forms.delete(form);
      changed();
    };
  }, [hasChanges]);
}
