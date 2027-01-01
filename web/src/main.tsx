import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./app/app.tsx";
import { watchPreferences } from "./lib/preferences.ts";
import "./index.css";

// Removed from the production build, together with the whole mock folder.
if (import.meta.env.MODE === "mock") {
  const { installMock } = await import("./mock/index.ts");
  installMock();
}

watchPreferences();

const root = document.getElementById("root");
if (!root) throw new Error("The page has no #root element");
createRoot(root).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
