import "@testing-library/jest-dom/vitest";
import { cleanup } from "@testing-library/react";
import { afterEach, beforeEach, vi } from "vitest";
import { resetStore } from "../api/store.ts";
import { resetStopped } from "../app/quit.tsx";
import { resetPreferences } from "../lib/preferences.ts";

// jsdom has no layout, so these browser features do nothing here.
window.scrollTo = () => {};
Element.prototype.scrollIntoView = () => {};
window.matchMedia = (query: string) =>
  ({
    matches: false,
    media: query,
    addEventListener: () => {},
    removeEventListener: () => {},
  }) as unknown as MediaQueryList;

// jsdom knows <dialog> but not how to open one as a modal.
HTMLDialogElement.prototype.showModal ??= function showModal(this: HTMLDialogElement) {
  this.setAttribute("open", "");
};
HTMLDialogElement.prototype.close ??= function close(this: HTMLDialogElement) {
  this.removeAttribute("open");
};

beforeEach(() => {
  window.location.hash = "";
  resetStore();
  resetPreferences();
  resetStopped();
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});
