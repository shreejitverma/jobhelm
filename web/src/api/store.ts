import { useCallback, useEffect, useSyncExternalStore } from "react";
import { ApiError, api } from "./client.ts";

/**
 * A small cache of API answers, shared by every component that asks for the same key.
 * Old data stays on screen while a fresh copy loads, and after a failed refresh.
 */
export type Resource<T> = {
  data: T | undefined;
  error: unknown;
  /** True while a request is running, including a refresh behind existing data. */
  loading: boolean;
};

type Entry = {
  state: Resource<unknown>;
  /** Each request takes a new number, so a slow old answer never replaces a newer one. */
  request: number;
  /** When the last request finished, to refresh old answers when a page opens again. */
  loadedAt: number;
  load: (() => Promise<unknown>) | undefined;
  listeners: Set<() => void>;
};

const EMPTY: Resource<unknown> = { data: undefined, error: undefined, loading: true };
const IDLE: Resource<unknown> = { data: undefined, error: undefined, loading: false };
const FRESH_FOR_MS = 15_000;
const entries = new Map<string, Entry>();

let reachable = true;
const reachabilityListeners = new Set<() => void>();

function setReachable(next: boolean): void {
  if (reachable === next) return;
  reachable = next;
  for (const listener of reachabilityListeners) listener();
}

function entryFor(key: string): Entry {
  let entry = entries.get(key);
  if (!entry) {
    entry = { state: EMPTY, request: 0, loadedAt: 0, load: undefined, listeners: new Set() };
    entries.set(key, entry);
  }
  return entry;
}

function publish(entry: Entry, state: Resource<unknown>): void {
  entry.state = state;
  for (const listener of entry.listeners) listener();
}

async function run(entry: Entry): Promise<void> {
  if (!entry.load) return;
  entry.request += 1;
  const request = entry.request;
  publish(entry, { ...entry.state, loading: true });
  try {
    const data = await entry.load();
    setReachable(true);
    if (request === entry.request) publish(entry, { data, error: undefined, loading: false });
  } catch (error) {
    setReachable(!(error instanceof ApiError && error.unreachable));
    if (request === entry.request) publish(entry, { ...entry.state, error, loading: false });
  }
  entry.loadedAt = Date.now();
}

/** Loads `key` once and keeps every user of it in step. A null key loads nothing. */
export function useResource<T>(
  key: string | null,
  load: () => Promise<T>,
): Resource<T> & { reload: () => void } {
  const subscribe = useCallback(
    (listener: () => void) => {
      if (key === null) return () => {};
      const entry = entryFor(key);
      entry.listeners.add(listener);
      return () => entry.listeners.delete(listener);
    },
    [key],
  );
  const state = useSyncExternalStore(subscribe, () =>
    key === null ? IDLE : entryFor(key).state,
  ) as Resource<T>;

  // `load` is fully described by `key`, so a new function for the same key is not a new request.
  // biome-ignore lint/correctness/useExhaustiveDependencies: see above
  useEffect(() => {
    if (key === null) return;
    const entry = entryFor(key);
    entry.load = load;
    const old = Date.now() - entry.loadedAt > FRESH_FOR_MS;
    if (entry.request === 0 || (!entry.state.loading && old)) void run(entry);
  }, [key]);

  const reload = useCallback(() => {
    if (key !== null) void run(entryFor(key));
  }, [key]);

  return { ...state, reload };
}

/** What is known about `key` right now, without loading it. */
export function peekResource<T>(key: string): T | undefined {
  return entries.get(key)?.state.data as T | undefined;
}

/** Replaces what is known about `key`, for an answer that already carries the new value. */
export function setResource<T>(key: string, data: T): void {
  const entry = entryFor(key);
  entry.request += 1;
  entry.loadedAt = Date.now();
  publish(entry, { data, error: undefined, loading: false });
}

/** Reloads what is on screen and forgets the rest. A prefix such as `jobs` also covers `jobs?...`. */
export async function invalidate(...prefixes: string[]): Promise<void> {
  const running: Promise<void>[] = [];
  for (const [key, entry] of entries) {
    if (!prefixes.some((prefix) => key === prefix || key.startsWith(`${prefix}?`))) continue;
    if (entry.listeners.size > 0) running.push(run(entry));
    else entries.delete(key);
  }
  await Promise.all(running);
}

/** Loads again what is on screen and is not fresh, for a page that stayed open. */
export function reloadOld(): void {
  for (const entry of entries.values()) {
    const old = Date.now() - entry.loadedAt > FRESH_FOR_MS;
    if (old && !entry.state.loading && entry.listeners.size > 0) void run(entry);
  }
}

/**
 * Asks JobHelm whether it is back, and then tries every failed request on screen again. The
 * question comes first, because there may be no such request on this page.
 */
export async function retryFailed(): Promise<void> {
  try {
    await api.health();
    setReachable(true);
  } catch (error) {
    setReachable(!(error instanceof ApiError && error.unreachable));
    return;
  }
  for (const entry of entries.values()) {
    if (entry.state.error !== undefined && entry.listeners.size > 0) void run(entry);
  }
}

/** False after a request that JobHelm did not answer, until one succeeds. */
export function useReachable(): boolean {
  return useSyncExternalStore(
    (listener) => {
      reachabilityListeners.add(listener);
      return () => reachabilityListeners.delete(listener);
    },
    () => reachable,
  );
}

/** For tests only. */
export function resetStore(): void {
  entries.clear();
  reachable = true;
}
