import { screen, within } from "@testing-library/react";
import { expect, it } from "vitest";
import type { Overview } from "../api/types.ts";
import { m } from "../messages.ts";
import type { MockServer } from "../mock/server.ts";
import { open, useServer } from "../test/render.tsx";

/** Answers with an overview in which some applications do not count. */
function leaveOut(server: MockServer, rates: number, sources: number, heard = 0) {
  const { handle } = server;
  server.handle = async (url, init) => {
    const answer = await handle(url, init);
    if (url.pathname !== "/api/overview") return answer;
    const overview = (await answer.json()) as Overview;
    overview.rates.left_out = rates;
    overview.rates.response_left_out = heard;
    if (heard > 0) overview.rates.interview = null;
    overview.sources.left_out = sources;
    return new Response(JSON.stringify(overview));
  };
}

it("says how many applications the interview numbers leave out, and why", async () => {
  leaveOut(useServer(), 12, 1);
  open("#/insights");
  expect(await screen.findByText(m.insights.leftOut(12))).toBeVisible();
  expect(screen.getByText(new RegExp(m.insights.sourcesLeftOut(1)))).toBeVisible();
  // One number for one thing: the funnel divides by all that were sent.
  const funnel = within(screen.getByRole("table", { name: m.insights.funnelCaption }));
  const row = (stage: string) => funnel.getByRole("rowheader", { name: stage }).closest("tr");
  expect(row(m.stages.applied)).toHaveTextContent("100%");
  expect(row(m.stages.interview)).not.toHaveTextContent("%");
  expect(screen.getAllByText(m.insights.ofKnown)).toHaveLength(2);
});

it("says nothing about that when none are left out", async () => {
  leaveOut(useServer(), 0, 0);
  open("#/insights");
  await screen.findByText(m.insights.funnelTitle);
  expect(screen.queryByText(/spreadsheet/)).toBeNull();
  expect(screen.queryByText(m.insights.ofKnown)).toBeNull();
  const funnel = within(screen.getByRole("table", { name: m.insights.funnelCaption }));
  expect(
    funnel.getByRole("rowheader", { name: m.stages.interview }).closest("tr"),
  ).toHaveTextContent("%");
});

it("names the base of the answers when some are not known", async () => {
  leaveOut(useServer(), 12, 1, 6);
  open("#/insights");
  expect(await screen.findByText(m.insights.ofAnswered)).toBeVisible();
  expect(screen.getByText(new RegExp(m.insights.heardLeftOut(6)))).toBeVisible();
  expect(screen.getByText(m.insights.rateUnknown)).toBeVisible();
});
