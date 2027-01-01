import { fireEvent, render } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { vi } from "vitest";
import { App } from "../app/app.tsx";
import { createMockServer, type MockServer } from "../mock/server.ts";

/** Sends every request to an in-page server, so tests never touch the network. */
export function useServer(kind: "full" | "empty" = "full"): MockServer {
  const server = createMockServer(kind);
  vi.stubGlobal("fetch", (input: string, init: RequestInit = {}) =>
    server.handle(new URL(input, "http://127.0.0.1:4627"), init),
  );
  return server;
}

/** Holds back the answers to some requests, and returns what lets them go. */
export function holdBack(matches: (path: string, method: string) => boolean): () => void {
  const working = globalThis.fetch;
  let release = () => {};
  const released = new Promise<void>((resolve) => {
    release = resolve;
  });
  vi.stubGlobal("fetch", async (input: string, init: RequestInit = {}) => {
    if (matches(input, init.method ?? "GET")) await released;
    return working(input, init);
  });
  return release;
}

/** Opens the whole app at an address such as `#/jobs`. */
export function open(hash: string) {
  window.location.hash = hash;
  const user = userEvent.setup();
  return { user, ...render(<App />) };
}

/** The requests that changed something. */
export function changes(server: MockServer) {
  return server.requests.filter((request) => request.method !== "GET");
}

/**
 * Fills in a part of a date, as in Chrome: no input event, an empty value, and only the field itself
 * knows that something is there. jsdom has no such dates, so this stands in for one.
 */
export function halfFill(field: HTMLElement, isHalf = true) {
  Object.defineProperty(field, "validity", {
    configurable: true,
    value: { badInput: isHalf, valid: !isHalf },
  });
  fireEvent.keyUp(field);
}
