import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { m } from "../messages.ts";
import { changes, open, useServer } from "../test/render.tsx";
import { queryOf, readFilters } from "./jobs.tsx";

const titles = async () =>
  within(await screen.findByRole("list", { name: m.jobs.listLabel }))
    .getAllByRole("link")
    .map((link) => link.textContent);

describe("filters in the address", () => {
  it("are read back, and nonsense is ignored", () => {
    const filters = readFilters(
      new URLSearchParams("text=nurse&levels=entry,boss&workplaces=remote&posted=7&page=3"),
    );
    expect(queryOf(filters)).toEqual({
      text: "nurse",
      levels: ["entry"],
      workplaces: ["remote"],
      posted_within_days: 7,
      include_closed: false,
      include_hidden: false,
      limit: 25,
      offset: 50,
    });
    expect(readFilters(new URLSearchParams("posted=99&page=-2"))).toMatchObject({
      posted: "any",
      page: 1,
    });
  });
});

describe("the Jobs page", () => {
  it("searches while typing and keeps the search in the address", async () => {
    useServer();
    const { user } = open("#/jobs");
    await titles();
    await user.type(screen.getByRole("searchbox", { name: m.jobs.search }), "electrician");
    await waitFor(async () => expect(await titles()).toHaveLength(4));
    expect(window.location.hash).toBe("#/jobs?text=electrician");
  });

  it("combines level, workplace, and date, and clears them together", async () => {
    useServer();
    const { user } = open("#/jobs");
    await titles();
    await user.click(screen.getByRole("button", { name: m.jobs.filters }));
    await user.click(screen.getByRole("checkbox", { name: m.levels.entry }));
    await user.click(screen.getByRole("checkbox", { name: m.workplaces.hybrid }));
    await user.selectOptions(screen.getByLabelText(m.jobs.posted), "7");
    await waitFor(async () =>
      expect(await titles()).toEqual([
        "Junior data analyst",
        "Graduate trainee, city services",
        "Graduate software engineer",
        "Business support officer",
      ]),
    );
    expect(screen.getByRole("button", { name: m.jobs.filtersActive(3) })).toBeVisible();

    await user.click(screen.getByRole("button", { name: m.jobs.clear }));
    await waitFor(async () => expect((await titles()).length).toBeGreaterThan(20));
    expect(window.location.hash).toBe("#/jobs");
  });

  it("says what to do when nothing matches", async () => {
    useServer();
    const { user } = open("#/jobs?text=astronaut");
    expect(await screen.findByText(m.jobs.noneTitle)).toBeVisible();
    await user.click(screen.getByRole("button", { name: m.jobs.clear }));
    expect((await titles()).length).toBeGreaterThan(20);
  });

  it("saves a job to the pipeline, and can undo it", async () => {
    const server = useServer();
    const before = server.state.applications.length;
    const { user } = open("#/jobs?job=5");
    const detail = await screen.findByRole("article", { name: m.jobs.detailLabel });
    await user.click(within(detail).getByRole("button", { name: m.jobs.save }));
    await within(detail).findByRole("button", { name: m.jobs.viewApplication });
    expect(server.state.applications.at(-1)).toMatchObject({
      job_id: 5,
      role: "Software engineer",
      stage: "saved",
      applied_on: null,
    });
    await user.click(await screen.findByRole("button", { name: m.common.undo }));
    await within(detail).findByRole("button", { name: m.jobs.save });
    expect(server.state.applications).toHaveLength(before);
  });

  it("hides a job, and can undo it", async () => {
    useServer();
    const { user } = open("#/jobs?job=5");
    await user.click(
      await screen.findByRole("button", { name: m.jobs.hideLabel("Software engineer") }),
    );
    await waitFor(async () => expect(await titles()).not.toContain("Software engineer"));
    await user.click(await screen.findByRole("button", { name: m.common.undo }));
    await waitFor(async () => expect(await titles()).toContain("Software engineer"));
  });

  it("shows markup in a description as plain text", async () => {
    const server = useServer();
    const job = server.state.jobs.find((each) => each.id === 5);
    if (!job) throw new Error("no job");
    job.description = '<img src="x" onerror="alert(1)"> <b>Great job</b>';
    job.url = "javascript:alert(1)";
    open("#/jobs?job=5");
    const detail = await screen.findByRole("article", { name: m.jobs.detailLabel });
    expect(detail).toHaveTextContent("<b>Great job</b>");
    expect(detail.querySelector("img, b")).toBeNull();
    expect(within(detail).queryByText(m.jobs.openPosting)).toBeNull();
  });

  it("offers to try again after a failure", async () => {
    const server = useServer();
    server.failNext("/jobs", 500, { error: "The database is busy. Try again in a moment." });
    const { user } = open("#/jobs");
    expect(await screen.findByRole("alert")).toHaveTextContent("The database is busy");
    await user.click(
      within(screen.getByRole("alert")).getByRole("button", { name: m.common.retry }),
    );
    expect((await titles()).length).toBeGreaterThan(20);
    expect(changes(server)).toEqual([]);
  });
});
