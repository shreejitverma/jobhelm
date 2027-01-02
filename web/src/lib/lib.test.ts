import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fullState } from "../mock/data.ts";
import { axisTop } from "../pages/insights.tsx";
import { sortApplications } from "../pages/pipeline.tsx";
import { addDays, daysFromToday, parseDate, today } from "./format.ts";
import { emptyDraft, movesForward, withStage } from "./stages.ts";

describe("calendar days", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date(2026, 9, 24, 23, 30));
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it("are tested west of UTC, where the clocks change", () => {
    // A test in UTC would pass with code that is wrong everywhere else.
    expect(new Date(2026, 9, 24).getTimezoneOffset()).toBe(420);
    expect(new Date(2026, 10, 7).getTimezoneOffset()).toBe(480);
  });

  it("do not shift with the time zone or late in the evening", () => {
    expect(today()).toBe("2026-10-24");
    expect(parseDate("2026-10-24").getDate()).toBe(24);
    expect(daysFromToday("2026-10-25")).toBe(1);
    expect(daysFromToday("2026-10-23")).toBe(-1);
  });

  it("count correctly when the clocks change", () => {
    expect(addDays("2026-10-24", 14)).toBe("2026-11-07");
    expect(daysFromToday("2026-11-07")).toBe(14);
  });
});

describe("stages", () => {
  it("fills in the date when a saved job is sent, and keeps one already there", () => {
    const saved = { ...emptyDraft(), stage: "saved" as const, applied_on: null };
    expect(withStage(saved, "applied").applied_on).toBe(today());
    expect(withStage(saved, "withdrawn").applied_on).toBeNull();
    const sent = { ...saved, stage: "applied" as const, applied_on: "2026-01-02" };
    expect(withStage(sent, "interview").applied_on).toBe("2026-01-02");
  });

  it("takes back a date that was only filled in when it was not sent after all", () => {
    const filled = { day: today(), wasSent: false };
    const applied = emptyDraft();
    expect(withStage(applied, "saved", filled).applied_on).toBeNull();
    expect(withStage(applied, "withdrawn", filled).applied_on).toBeNull();
    const again = withStage(withStage(applied, "withdrawn", filled), "applied");
    expect(again.applied_on).toBe(today());
    // A date the user typed is not filled in, even when it is the same day.
    expect(withStage(applied, "saved").applied_on).toBe(today());
    // What was stored as sent was sent, also when it is withdrawn later.
    const sent = { day: today(), wasSent: true };
    expect(withStage(applied, "withdrawn", sent).applied_on).toBe(today());
  });

  it("lets an email move an application on, never back or out of a closed stage", () => {
    expect(movesForward("applied", "interview")).toBe(true);
    expect(movesForward("offer", "rejected")).toBe(true);
    expect(movesForward("interview", "applied")).toBe(false);
    expect(movesForward("rejected", "interview")).toBe(false);
    expect(movesForward("applied", "applied")).toBe(false);
  });
});

describe("the pipeline table", () => {
  it("sorts both ways and keeps empty dates last", () => {
    const { applications } = fullState();
    for (const down of [false, true]) {
      const dates = sortApplications(applications, { key: "applied_on", down }).map(
        (each) => each.applied_on,
      );
      const filled = dates.filter((date) => date !== null);
      expect(dates.slice(filled.length).every((date) => date === null)).toBe(true);
      const sorted = [...filled].sort();
      expect(filled).toEqual(down ? sorted.reverse() : sorted);
    }
  });

  it("sorts stages by progress, not by name", () => {
    const { applications } = fullState();
    const first = sortApplications(applications, { key: "stage", down: false })[0];
    expect(first?.stage).toBe("saved");
  });
});

it("gives the chart a round top that fits the highest bar", () => {
  expect([1, 4, 5, 11, 21, 41].map(axisTop)).toEqual([4, 4, 10, 20, 40, 100]);
});
