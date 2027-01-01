import { useSyncExternalStore } from "react";

/**
 * Pages live after the `#`, so every address works without help from the server.
 * An address looks like `#/jobs?text=nurse`.
 */
export const PAGES = [
  "today",
  "jobs",
  "pipeline",
  "inbox",
  "cv",
  "people",
  "insights",
  "settings",
] as const;
/** These have an address but no place in the menus. */
const ROUTES = [...PAGES, "import", "setup"] as const;
export type PageName = (typeof ROUTES)[number];
export type Route = { page: PageName; params: URLSearchParams };

function parse(hash: string): Route {
  const [path = "", query = ""] = hash.replace(/^#\/?/, "").split("?", 2);
  const page = ROUTES.find((name) => name === path) ?? "today";
  return { page, params: new URLSearchParams(query) };
}

let currentHash = "";
let currentRoute: Route = parse("");

function snapshot(): Route {
  if (window.location.hash !== currentHash) {
    currentHash = window.location.hash;
    currentRoute = parse(currentHash);
  }
  return currentRoute;
}

export type Params = Record<string, string | number | boolean | null | undefined>;

export function href(page: PageName, params: Params = {}): string {
  const query = new URLSearchParams();
  for (const [key, value] of Object.entries(params)) {
    if (value !== null && value !== undefined && value !== "" && value !== false) {
      query.set(key, String(value));
    }
  }
  const encoded = query.toString();
  return `#/${page}${encoded ? `?${encoded}` : ""}`;
}

/** `replace` changes the address without adding a step to the Back button. */
export function navigate(page: PageName, params: Params = {}, replace = false): void {
  const target = href(page, params);
  if (target === window.location.hash) return;
  if (replace) {
    window.history.replaceState(null, "", target);
    window.dispatchEvent(new HashChangeEvent("hashchange"));
  } else {
    window.location.hash = target;
  }
}

export function useRoute(): Route {
  return useSyncExternalStore((listener) => {
    window.addEventListener("hashchange", listener);
    return () => window.removeEventListener("hashchange", listener);
  }, snapshot);
}
