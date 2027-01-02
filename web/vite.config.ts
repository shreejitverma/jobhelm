import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [react(), tailwindcss()],
  server: {
    host: "127.0.0.1",
    port: 5180,
    strictPort: true,
    // With `npm run dev`, the real server answers the API.
    // It refuses changes whose host and origin differ, so the host is passed on as it is.
    // `changeOrigin` is spelled out because Vite turns it on for the short form.
    proxy: {
      "/api": {
        target: process.env.JOBHELM_URL ?? "http://127.0.0.1:4627",
        changeOrigin: false,
      },
    },
  },
  preview: { host: "127.0.0.1", port: 5181, strictPort: true },
  build: {
    target: "es2023",
    // The page runs under a strict Content-Security-Policy, so nothing becomes a data: link.
    assetsInlineLimit: 0,
    modulePreload: { polyfill: false },
  },
  test: {
    environment: "jsdom",
    // West of UTC and with summer time, because in UTC a wrong date calculation goes unnoticed.
    env: { TZ: "America/Los_Angeles" },
    setupFiles: ["src/test/setup.ts"],
    include: ["src/**/*.test.{ts,tsx}"],
    css: false,
    restoreMocks: true,
    // A test that opens the whole app takes seconds on a busy computer.
    testTimeout: 20_000,
  },
});
