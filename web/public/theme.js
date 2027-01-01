// Runs before the first paint so the page never flashes the wrong theme.
// Keep the key and values in step with src/lib/preferences.ts.
(() => {
  let choice = "dark";
  try {
    choice = JSON.parse(localStorage.getItem("jobhelm.theme") ?? '"dark"');
  } catch {
    // Storage is blocked or damaged: keep the default.
  }
  const light =
    choice === "light" ||
    (choice === "system" && matchMedia("(prefers-color-scheme: light)").matches);
  document.documentElement.dataset.theme = light ? "light" : "dark";
})();
