import { useSyncExternalStore } from "react";
import type { Level, Workplace } from "../api/types.ts";

/**
 * What is kept in this browser: how JobHelm looks, and what the user is looking for. So no backup
 * has it. Everything else lives in JobHelm's database.
 */
export type Theme = "dark" | "light" | "system";

/** What the user is looking for. It picks the new jobs shown on Today. */
export type LookingFor = {
  text: string;
  /** Where, as the user typed it. */
  place: string;
  levels: Level[];
  workplaces: Workplace[];
};

export const ANYTHING: LookingFor = { text: "", place: "", levels: [], workplaces: [] };

type Values = {
  theme: Theme;
  setupDone: boolean;
  lookingFor: LookingFor | null;
};

const PREFIX = "jobhelm.";
const DEFAULTS: Values = { theme: "dark", setupDone: false, lookingFor: null };
const listeners = new Set<() => void>();
let values: Values = readAll();

function read<K extends keyof Values>(key: K): Values[K] {
  try {
    const stored = localStorage.getItem(PREFIX + key);
    return stored === null ? DEFAULTS[key] : (JSON.parse(stored) as Values[K]);
  } catch {
    // Storage is blocked or damaged: the default still works for this visit.
    return DEFAULTS[key];
  }
}

function readAll(): Values {
  const lookingFor = read("lookingFor");
  return {
    theme: read("theme"),
    setupDone: read("setupDone"),
    // What an older version saved has no place, and can have a level that no job states any more.
    lookingFor: lookingFor && {
      ...ANYTHING,
      ...lookingFor,
      levels: (lookingFor.levels ?? []).filter((level) => level !== "mid"),
    },
  };
}

function applyTheme(): void {
  const { theme } = values;
  const light =
    theme === "light" ||
    (theme === "system" && window.matchMedia("(prefers-color-scheme: light)").matches);
  document.documentElement.dataset.theme = light ? "light" : "dark";
}

function announce(): void {
  applyTheme();
  for (const listener of listeners) listener();
}

export function setPreference<K extends keyof Values>(key: K, value: Values[K]): void {
  values = { ...values, [key]: value };
  try {
    localStorage.setItem(PREFIX + key, JSON.stringify(value));
  } catch {
    // Storage is blocked: the choice lasts until the page closes.
  }
  announce();
}

export function usePreferences(): Values {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => values,
  );
}

/** Keeps the page in step with the system theme and with other tabs. Call once at start. */
export function watchPreferences(): void {
  applyTheme();
  window.matchMedia("(prefers-color-scheme: light)").addEventListener("change", applyTheme);
  window.addEventListener("storage", () => {
    values = readAll();
    announce();
  });
}

/** For tests only. */
export function resetPreferences(): void {
  localStorage.clear();
  values = readAll();
  announce();
}
