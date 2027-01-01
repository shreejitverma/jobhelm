import { createMockServer } from "./server.ts";

/**
 * Answers `/api` inside the page, for `npm run dev:mock`. Nothing is saved: a reload starts again.
 *
 * Add one of these to the address, before the `#`:
 * - `?mock=empty` is a brand new user, with the guided setup
 * - `?mock=ai` has an AI provider connected
 * - `?mock=down` is JobHelm not answering
 * - `?mock=errors` fails every request
 */
export function installMock(): void {
  const mode = new URLSearchParams(window.location.search).get("mock");
  const server = createMockServer(mode === "empty" ? "empty" : "full");
  if (mode === "ai") {
    server.ai = {
      connected: true,
      provider: "anthropic",
      model: "claude-opus-5-6",
      base_url: null,
      has_key: true,
    };
  }
  const realFetch = window.fetch.bind(window);

  window.fetch = async (input, init = {}) => {
    const url = new URL(input instanceof Request ? input.url : input, window.location.href);
    if (!url.pathname.startsWith("/api/")) return realFetch(input, init);
    const slow = url.pathname.startsWith("/api/ai/") ? 1_200 : 120 + Math.random() * 160;
    await new Promise((resolve) => setTimeout(resolve, slow));
    if (mode === "down") throw new TypeError("Failed to fetch");
    if (mode === "errors") return new Response("{}", { status: 500 });
    return server.handle(url, init);
  };
  console.info("JobHelm is using made-up data. Nothing is saved.");
}
