import { spawnSync } from "node:child_process";
import { cpSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, expect, it } from "vitest";

const folders: string[] = [];
afterEach(() => {
  for (const folder of folders.splice(0)) rmSync(folder, { recursive: true });
});

/** Runs the check on a build with this page, in a folder whose name a URL has to escape. */
function check(page: string) {
  const folder = mkdtempSync(join(tmpdir(), "job helm 100% "));
  folders.push(folder);
  mkdirSync(join(folder, "scripts"));
  mkdirSync(join(folder, "dist"));
  cpSync("scripts/check-build.mjs", join(folder, "scripts", "check-build.mjs"));
  writeFileSync(join(folder, "dist", "index.html"), page);
  return spawnSync(process.execPath, [join(folder, "scripts", "check-build.mjs")], {
    encoding: "utf8",
  });
}

it("finds the build in any folder, and refuses inline code", () => {
  const good = check('<script src="/app.js"></script>');
  expect(good.stderr).toBe("");
  expect(good.status).toBe(0);
  const bad = check("<script>start()</script>");
  expect(bad.stderr).toContain("index.html has an inline script");
  expect(bad.status).toBe(1);
});
