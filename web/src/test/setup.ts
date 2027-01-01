import "@testing-library/jest-dom/vitest";
import { cleanup } from "@testing-library/react";
import { afterEach, beforeEach, vi } from "vitest";
import { resetStore } from "../api/store.ts";
import { resetStopped } from "../app/quit.tsx";
import { forgetAll } from "../lib/kept.ts";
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

// jsdom knows <dialog> but not how to open one as a modal. Like a browser, this moves the focus
// into it, and gives it back after.
const focusedBefore = new WeakMap<HTMLDialogElement, Element | null>();
HTMLDialogElement.prototype.showModal ??= function showModal(this: HTMLDialogElement) {
  if (this.hasAttribute("open")) return;
  focusedBefore.set(this, document.activeElement);
  this.setAttribute("open", "");
  this.querySelector<HTMLElement>("button, input, select, textarea, a[href]")?.focus();
};
HTMLDialogElement.prototype.close ??= function close(this: HTMLDialogElement) {
  this.removeAttribute("open");
  // A browser only gives the focus back when the dialog is still in the page as it closes.
  if (!this.isConnected) return;
  const before = focusedBefore.get(this);
  if (before instanceof HTMLElement && before.isConnected) before.focus();
};

beforeEach(() => {
  window.location.hash = "";
  resetStore();
  forgetAll();
  resetPreferences();
  resetStopped();
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});
