import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { expect, it } from "vitest";
import type { CvReview } from "../api/types.ts";
import { createMockServer } from "./server.ts";

/** The checks JobHelm really has, with the most points each can cost, from their documentation. */
const CHECKS = new Map(
  [
    ...readFileSync("../docs/CV_CHECKS.md", "utf8").matchAll(/^\| `(\w+)` \| (\w+) \| (\d+) \|/gm),
  ].map(([, code = "", severity = "", most = ""]) => [code, { severity, most: Number(most) }]),
);

it("finds in a CV only what the real check can find", async () => {
  const server = createMockServer();
  const answer = await server.handle(new URL("http://127.0.0.1/api/cv/review"), {
    method: "POST",
    headers: { "X-JobHelm": "1" },
    body: "{}",
  });
  const { findings } = (await answer.json()) as CvReview;
  expect(findings.length).toBeGreaterThan(0);
  for (const { code, severity, points } of findings) {
    const real = CHECKS.get(code);
    expect(real, code).toBeDefined();
    expect(severity, code).toBe(real?.severity);
    expect(points, code).toBeLessThanOrEqual(real?.most ?? 0);
  }
});

it("has no icon that nothing shows", () => {
  const icons = readFileSync("src/ui/icons.tsx", "utf8");
  const names = [...icons.matchAll(/^ {2}(\w+): [(<]/gm)].map(([, name]) => name);
  const code = readdirSync("src", { recursive: true, encoding: "utf8" })
    .filter((name) => /\.tsx?$/.test(name) && !name.endsWith("icons.tsx"))
    .map((name) => readFileSync(join("src", name), "utf8"))
    .join("\n");
  expect(names.length).toBeGreaterThan(20);
  // Pages have an icon of their own, which is found by the name of the page.
  expect(names.filter((name) => !code.includes(`"${name}"`))).toEqual([]);
});
