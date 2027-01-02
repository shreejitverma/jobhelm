import { readFileSync } from "node:fs";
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
