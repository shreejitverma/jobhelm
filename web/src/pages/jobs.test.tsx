import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { addDays, today } from "../lib/format.ts";
import { m } from "../messages.ts";
import { changes, holdBack, open, useServer } from "../test/render.tsx";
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
      place: "",
      elsewhere: false,
      states_pay: false,
      levels: ["entry"],
      unstated_level: false,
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
  it("does not say that no jobs match when the boards were not read lately", async () => {
    const server = useServer();
    const last_read = new Date(Date.now() - 6 * 24 * 3_600_000).toISOString();
    server.state.boards = server.state.boards.map((each) => ({ ...each, last_read, error: null }));
    const { user } = open("#/jobs?posted=1&text=astronaut");
    expect(await screen.findByText(m.boards.oldTitle("6 days ago"))).toBeVisible();
    expect(screen.queryByText(m.jobs.noneTitle)).toBeNull();
    await user.click(screen.getByRole("button", { name: m.jobs.clear }));
    expect((await titles()).length).toBeGreaterThan(20);
    expect(screen.getByText(new RegExp(m.boards.oldTitle("6 days ago")))).toBeVisible();
  });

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
      expect(await titles()).toEqual(["Junior data analyst", "Graduate trainee, city services"]),
    );
    expect(screen.getByRole("button", { name: m.jobs.filtersActive(3) })).toBeVisible();

    await user.click(screen.getByRole("button", { name: m.jobs.clear }));
    await waitFor(async () => expect((await titles()).length).toBeGreaterThan(20));
    expect(window.location.hash).toBe("#/jobs");
  });

  it("says what to do when nothing matches", async () => {
    const server = useServer();
    for (const board of server.state.boards) board.error = null;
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

  it("keeps a saved job that was changed before the undo", async () => {
    const server = useServer();
    const { user } = open("#/jobs?job=5");
    const detail = await screen.findByRole("article", { name: m.jobs.detailLabel });
    await user.click(within(detail).getByRole("button", { name: m.jobs.save }));
    await user.click(await within(detail).findByRole("button", { name: m.jobs.viewApplication }));
    await user.type(await screen.findByLabelText(/^Notes/), "Ask Imani about the team");
    await user.click(screen.getByRole("button", { name: m.application.save }));
    await screen.findByText(m.application.saved);
    const added = server.state.applications.at(-1);
    if (!added) throw new Error("nothing was added");
    await user.click(screen.getByRole("button", { name: m.common.undo }));
    expect(await screen.findByText(m.application.keptSinceAdded(added.company))).toBeVisible();
    expect(screen.queryByText(m.common.undone)).toBeNull();
    expect(server.state.applications.at(-1)).toMatchObject({
      job_id: 5,
      notes: "Ask Imani about the team",
    });
  });

  it("does not wait for the job board after a change is saved", async () => {
    const server = useServer();
    const { user } = open("#/jobs?job=5");
    const detail = await screen.findByRole("article", { name: m.jobs.detailLabel });
    await waitFor(() => expect(within(detail).queryByText(m.jobs.loadingDescription)).toBeNull());
    const release = holdBack((path, method) => method === "GET" && path === "/api/jobs/5");

    const save = within(detail).getByRole("button", { name: m.jobs.save });
    fireEvent.click(save);
    fireEvent.click(save);
    expect(await screen.findByText(m.jobs.savedToast("Software engineer"))).toBeVisible();
    await user.click(await within(detail).findByRole("button", { name: m.jobs.viewApplication }));
    expect(changes(server)).toHaveLength(1);

    await user.type(await screen.findByLabelText(/^Notes/), "Ask about the team");
    await user.click(screen.getByRole("button", { name: m.application.save }));
    expect(await screen.findByText(m.application.saved)).toBeVisible();
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(server.state.applications.at(-1)?.notes).toBe("Ask about the team");
    release();
  });

  it("goes to the last page that has jobs when a page becomes empty", async () => {
    const server = useServer();
    server.state.jobs = server.state.jobs.filter((job) => !job.closed_at && !job.hidden);
    server.state.jobs.length = 25;
    open("#/jobs?page=2");
    await waitFor(() => expect(window.location.hash).toBe("#/jobs"));
    expect(await titles()).toHaveLength(25);
    expect(screen.queryByText(m.jobs.noneTitle)).toBeNull();
  });

  it.each([
    ["was never read", null, /The site did not answer\. Not read yet\./],
    ["fails since an earlier read", 3, /The site did not answer\. Last read 3 days ago\./],
  ])("shows why there are no jobs when a board %s", async (_, days, reason) => {
    const server = useServer();
    server.state.jobs = [];
    server.state.applications = [];
    const last_read = days === null ? null : new Date(Date.now() - days * 86_400_000).toISOString();
    server.state.boards = server.state.boards.slice(0, 1).map((board) => ({
      ...board,
      last_read,
      error: "The site did not answer.",
    }));
    const { unmount } = open("#/jobs");
    expect(await screen.findByText(m.boards.failingTitle)).toBeVisible();
    expect(screen.getByText(reason)).toBeVisible();
    expect(screen.queryByText(m.jobs.noneTitle)).toBeNull();
    unmount();
    open("#/today");
    expect(await screen.findByText(m.boards.failingTitle)).toBeVisible();
    expect(screen.queryByText(m.today.noNewJobs)).toBeNull();
  });

  it("says when the job itself could not be read, and can try again", async () => {
    const server = useServer();
    const job = server.state.jobs.find((each) => each.id === 5);
    if (!job) throw new Error("no job");
    job.service = "SmartRecruiters";
    server.failNext("/jobs/5", 500, { error: "Could not read the jobs." });
    const { user } = open("#/jobs?job=5");
    const detail = within(await screen.findByRole("article", { name: m.jobs.detailLabel }));
    expect(await detail.findByText("Could not read the jobs.")).toBeVisible();
    expect(detail.queryByText(m.jobs.noDescription)).toBeNull();
    await user.click(detail.getByRole("button", { name: m.common.retry }));
    await waitFor(() => expect(detail.queryByText("Could not read the jobs.")).toBeNull());
    expect(job.description).not.toBe("");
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

  it("does not claim that a job is gone when its board is no longer watched", async () => {
    const server = useServer();
    const { user } = open("#/settings?section=boards");
    await user.click(
      await screen.findByRole("button", { name: m.boards.remove("Copperline Electric") }),
    );
    await user.click(screen.getByRole("button", { name: m.boards.removeConfirm }));
    await screen.findByText(m.boards.removed("Copperline Electric"));
    const job = server.state.jobs.find((each) => each.title === "Electrician");
    expect(job?.closed_at).not.toBeNull();

    window.location.hash = `#/jobs?job=${job?.id}`;
    const detail = within(await screen.findByRole("article", { name: m.jobs.detailLabel }));
    expect(await detail.findByText(m.jobs.closedHint)).toBeVisible();
    expect(detail.getByRole("link", { name: new RegExp(m.jobs.openPosting) })).toBeVisible();
  });

  it("says how many jobs state no level, and shows them after the others", async () => {
    const server = useServer();
    const silent = server.state.jobs.find((each) => each.title === "Home care assistant");
    if (!silent) throw new Error("no job");
    for (const job of server.state.jobs) job.level ??= "senior";
    silent.level = null;
    const { user } = open("#/jobs?levels=entry");
    const before = await titles();
    expect(before).not.toContain("Home care assistant");
    expect(screen.getByText(m.jobs.unstated(1))).toBeVisible();
    await user.click(screen.getByRole("button", { name: m.jobs.showMore }));
    await waitFor(async () => expect((await titles()).at(-1)).toBe("Home care assistant"));
    expect(window.location.hash).toContain("unstated=true");
    const row = screen.getByRole("link", { name: "Home care assistant" }).closest("li");
    expect(row).toHaveTextContent(m.jobs.levelUnstated);
    await user.click(screen.getByRole("button", { name: m.jobs.hideMore }));
    await waitFor(async () => expect(await titles()).not.toContain("Home care assistant"));
  });

  it("says how many jobs are in other places, and shows them last", async () => {
    useServer();
    const { user } = open("#/jobs?place=leeds&posted=14");
    const before = await titles();
    expect(before).not.toContain("Ward nurse, surgery");
    const more = screen.getByText(/look like they are in other places/);
    await user.click(within(more).getByRole("button", { name: m.jobs.showMore }));
    await screen.findByText(/are shown after the others/);
    window.location.hash = "#/jobs?place=leeds&posted=14&elsewhere=true";
    await waitFor(async () => expect((await titles()).length).toBeGreaterThan(before.length));
    expect((await titles()).slice(0, before.length)).toEqual(before);
    const row = screen.getByRole("link", { name: "Ward nurse, surgery" }).closest("li");
    expect(row).toHaveTextContent(m.jobs.otherPlace);
  });

  it.each([
    ["shown", "", m.jobs.showMore],
    ["hidden", "&elsewhere=true", m.jobs.hideMore],
  ])("keeps its numbers with their list while more jobs are %s", async (_, asked, name) => {
    const server = useServer();
    const nurse = server.state.jobs.find((each) => each.title === "Ward nurse, surgery");
    if (!nurse) throw new Error("no job");
    for (let id = 900; id < 1000; id++) server.state.jobs.push({ ...nurse, id });
    const { user } = open(`#/jobs?place=leeds&posted=14${asked}`);
    const button = await screen.findByRole("button", { name });
    const numbers = () => [
      screen.getByText(/jobs? found/).textContent,
      screen.getByText(/look like they are in other places/).textContent,
      screen.queryByText(/^Page /)?.textContent,
    ];
    const before = numbers();
    const release = holdBack((path) => path.includes("/jobs?"));
    await user.click(button);
    expect(window.location.hash.includes("elsewhere=true")).toBe(asked === "");
    expect(numbers()).toEqual(before);
    release();
    await waitFor(() => expect(screen.queryByRole("button", { name })).toBeNull());
    expect(numbers()[0]).toBe(before[0]);
  });

  it("offers to clear a search that finds nothing, also without any job board", async () => {
    const server = useServer();
    server.state.boards = [];
    const { user } = open("#/jobs?text=zebra");
    expect(await screen.findByText(m.jobs.noneTitle)).toBeVisible();
    expect(screen.queryByText(m.jobs.emptyTitle)).toBeNull();
    await user.click(screen.getByRole("button", { name: m.jobs.clear }));
    expect((await titles()).length).toBeGreaterThan(20);
  });

  it("does not speak of filters when there are none", async () => {
    const server = useServer();
    server.state.jobs = [];
    for (const board of server.state.boards) board.error = null;
    open("#/jobs");
    expect(await screen.findByText(m.jobs.emptyTitle)).toBeVisible();
    expect(screen.queryByText(m.jobs.noneTitle)).toBeNull();
  });

  it("says so when every job that fits states no level", async () => {
    const server = useServer();
    for (const job of server.state.jobs) job.level = null;
    const { user } = open("#/jobs?levels=lead");
    await user.click(await screen.findByRole("button", { name: m.jobs.showMore }));
    expect((await titles()).length).toBeGreaterThan(20);
  });

  it("shows the jobs of yesterday and today with the shortest date filter", async () => {
    const server = useServer();
    const named = ["Today", "Yesterday", "Before"];
    named.forEach((title, at) => {
      const job = server.state.jobs[at];
      if (job) Object.assign(job, { title, posted_on: addDays(today(), -at), closed_at: null });
    });
    const { user } = open("#/jobs");
    await user.selectOptions(await screen.findByLabelText(m.jobs.posted), "Since yesterday");
    await waitFor(async () => expect(await titles()).not.toContain("Before"));
    expect(await titles()).toEqual(expect.arrayContaining(["Today", "Yesterday"]));
  });

  it("opens a job that the list does not show, such as a closed one", async () => {
    const server = useServer();
    const closed = server.state.jobs.find((job) => job.closed_at);
    if (!closed) throw new Error("no closed job");
    open(`#/jobs?job=${closed.id}`);
    const detail = await screen.findByRole("article", { name: m.jobs.detailLabel });
    expect(within(detail).getByRole("heading", { name: closed.title })).toBeVisible();
    expect(within(detail).getByText(m.jobs.closedHint)).toBeVisible();
    expect(await titles()).not.toContain(closed.title);
  });

  it("gets a description that the list leaves out, and says when it cannot", async () => {
    const server = useServer();
    const job = server.state.jobs.find((each) => each.service === "SmartRecruiters");
    if (!job) throw new Error("no such job");
    server.failNext(`/jobs/${job.id}`, 200, {
      ...job,
      description: "",
      description_error: "The board did not answer.",
    });
    const { user } = open(`#/jobs?job=${job.id}`);
    const detail = within(await screen.findByRole("article", { name: m.jobs.detailLabel }));
    expect(await detail.findByText("The board did not answer.")).toBeVisible();
    await user.click(detail.getByRole("button", { name: m.common.retry }));
    expect(await detail.findByText(/What you will do/)).toBeVisible();
  });

  it("credits a feed, and links to the job there", async () => {
    const server = useServer();
    const job = server.state.jobs.find((each) => each.from_feed);
    if (!job) throw new Error("no feed job");
    open(`#/jobs?text=bookkeeper&job=${job.id}`);
    const detail = within(await screen.findByRole("article", { name: m.jobs.detailLabel }));
    const credit = detail.getByRole("link", { name: new RegExp(m.jobs.credit("Remotive")) });
    expect(credit).toHaveAttribute("href", job.url);
    const list = within(await screen.findByRole("list", { name: m.jobs.listLabel }));
    expect(list.getByText(/via Remotive/)).toBeVisible();
  });

  it("is where an application leads back to", async () => {
    const server = useServer();
    const application = server.state.applications.find((each) => each.job_id !== null);
    if (!application) throw new Error("no application");
    const { user } = open("#/pipeline");
    await user.click(
      (await screen.findAllByRole("button", { name: new RegExp(application.role) }))[0] as Element,
    );
    await user.click(await screen.findByRole("link", { name: m.application.viewJob }));
    expect(window.location.hash).toBe(`#/jobs?job=${application.job_id}`);
    const detail = await screen.findByRole("article", { name: m.jobs.detailLabel });
    expect(within(detail).getByRole("button", { name: m.jobs.viewApplication })).toBeVisible();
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

describe("finding jobs by place and pay", () => {
  it("keeps unclear places in the list and says so", async () => {
    useServer();
    const { user } = open("#/jobs");
    await titles();
    await user.type(screen.getByRole("searchbox", { name: m.jobs.place }), "leeds");
    await waitFor(() => expect(window.location.hash).toBe("#/jobs?place=leeds"));
    await waitFor(async () => expect(await titles()).toContain("Primary school teacher"));
    await waitFor(async () => expect(await titles()).not.toContain("Brand designer"));
    expect((await screen.findAllByText(m.jobs.locationUnclear)).length).toBeGreaterThan(0);
  });

  it("says when it does not know a place, and shows jobs everywhere", async () => {
    useServer();
    open("#/jobs?place=Qwertyville");
    expect(await screen.findByText(m.jobs.placeUnknown("Qwertyville"))).toBeVisible();
    expect((await titles()).length).toBeGreaterThan(20);
  });

  it("can show only jobs that say what they pay", async () => {
    useServer();
    const { user } = open("#/jobs");
    await titles();
    await user.click(screen.getByRole("button", { name: m.jobs.filters }));
    await user.click(screen.getByRole("checkbox", { name: m.jobs.statesPay }));
    await waitFor(async () => expect(await titles()).not.toContain("Junior data analyst"));
    expect(screen.getAllByText("£31,000 to £38,000 per year").length).toBeGreaterThan(0);
  });

  it("says how long a job has been up once that is a while", async () => {
    const server = useServer();
    const job = server.state.jobs.find((each) => each.id === 5);
    if (!job) throw new Error("no job");
    job.posted_on = "2020-01-01";
    open("#/jobs?job=5");
    expect(await screen.findByText(m.jobs.oldHint)).toBeVisible();
    window.location.hash = "#/jobs?job=6";
    await screen.findByRole("heading", { name: "Brand designer" });
    expect(screen.queryByText(m.jobs.oldHint)).toBeNull();
  });
});

describe("adding a job", () => {
  it("says why a link is not enough, asks for the text, and keeps it", async () => {
    const server = useServer();
    const { user } = open("#/jobs");
    await user.click(await screen.findByRole("button", { name: m.addJob.open }));
    await user.type(screen.getByLabelText(m.addJob.url), "https://www.linkedin.com/jobs/view/7");
    await user.click(screen.getByRole("button", { name: m.addJob.add }));
    expect(await screen.findByText(/does not allow apps to read/)).toBeVisible();

    await user.click(screen.getByLabelText(m.addJob.text));
    await user.paste("Night nurse\n\nYou will look after patients.");
    expect(screen.getByLabelText(m.addJob.jobTitle)).toHaveValue("Night nurse");
    await user.click(screen.getByRole("button", { name: m.addJob.add }));
    expect(await screen.findByText(m.addJob.needsAll)).toBeVisible();
    await user.type(screen.getByLabelText(m.addJob.company), "Initech Care");
    await user.click(screen.getByRole("button", { name: m.addJob.add }));
    const detail = await screen.findByRole("article", { name: m.jobs.detailLabel });
    expect(within(detail).getByRole("heading", { name: "Night nurse" })).toBeVisible();
    expect(within(detail).getByText(new RegExp(m.jobs.addedByYou))).toBeVisible();
    expect(server.state.jobs.at(-1)).toMatchObject({ source: "added", company: "Initech Care" });
  });

  it("keeps a pasted posting when the page is left with Back", async () => {
    const server = useServer();
    const { user } = open("#/today");
    await screen.findByRole("heading", { level: 1 });
    window.location.hash = "#/jobs";
    const openForm = async () => {
      await user.click(await screen.findByRole("button", { name: m.addJob.open }));
    };
    await openForm();
    await user.click(screen.getByRole("button", { name: m.addJob.noLink }));
    await user.type(screen.getByLabelText(m.addJob.text), "A long posting");
    await user.type(screen.getByLabelText(m.addJob.company), "Bakery");
    window.location.hash = "#/today";
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    window.location.hash = "#/jobs";
    await openForm();
    expect(screen.getByLabelText(m.addJob.text)).toHaveValue("A long posting");
    expect(screen.getByLabelText(m.addJob.company)).toHaveValue("Bakery");

    // Once it is added, or thrown away, the form is empty again.
    await user.click(screen.getByRole("button", { name: m.addJob.add }));
    await waitFor(() => expect(server.state.jobs.at(-1)?.company).toBe("Bakery"));
    await openForm();
    await user.type(screen.getByLabelText(new RegExp(m.addJob.url)), "https://x.example");
    await user.click(screen.getByRole("button", { name: m.common.close }));
    await user.click(screen.getByRole("button", { name: m.application.discard }));
    await openForm();
    expect(screen.getByLabelText(new RegExp(m.addJob.url))).toHaveValue("");
  });

  it("leaves a new draft alone when an earlier job is added late", async () => {
    const server = useServer();
    const { user } = open("#/jobs");
    const openForm = async () => {
      await user.click(await screen.findByRole("button", { name: m.addJob.open }));
    };
    await openForm();
    await user.click(screen.getByRole("button", { name: m.addJob.noLink }));
    await user.type(screen.getByLabelText(m.addJob.text), "First");
    await user.type(screen.getByLabelText(m.addJob.company), "Bakery");
    const release = holdBack((path, method) => method === "POST" && path === "/api/jobs");
    await user.click(screen.getByRole("button", { name: m.addJob.add }));
    window.location.hash = "#/today";
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    window.location.hash = "#/jobs";
    await openForm();
    await user.clear(screen.getByLabelText(m.addJob.text));
    await user.type(screen.getByLabelText(m.addJob.text), "Second");
    release();
    expect(await screen.findByText(new RegExp(m.addJob.added("First")))).toBeVisible();
    expect(server.state.jobs.at(-1)?.description).toBe("First");
    expect(screen.getByLabelText(m.addJob.text)).toHaveValue("Second");
    expect(window.location.hash).toBe("#/jobs");
  });

  it("says how old the list is, and that a board failed, above jobs that are shown", async () => {
    const server = useServer();
    const [failed, ...others] = server.state.boards;
    if (!failed) throw new Error("no board");
    const old = `${addDays(today(), -14)}T12:00:00Z`;
    for (const board of others) Object.assign(board, { last_read: old, error: null });
    Object.assign(failed, { last_read: old, error: "It did not answer." });
    open("#/jobs");
    expect(await screen.findByText(/Your job boards were last checked/)).toBeVisible();
    expect(screen.getByText(/1 job board could not be read in full/)).toBeVisible();
    expect(screen.getByRole("link", { name: m.boards.seeBoards })).toHaveAttribute(
      "href",
      "#/settings?section=boards",
    );
  });

  it("shows an old description with the reason why there is no newer one", async () => {
    const server = useServer();
    const job = server.state.jobs.find((each) => each.description && !each.closed_at);
    if (!job) throw new Error("no such job");
    job.description_error = "The board did not answer.";
    open(`#/jobs?job=${job.id}`);
    const detail = within(await screen.findByRole("article", { name: m.jobs.detailLabel }));
    expect(await detail.findByText("The board did not answer.")).toBeVisible();
    expect(detail.getByText(m.jobs.descriptionOld)).toBeVisible();
  });

  it("asks when a job like it is there, and can keep both", async () => {
    const server = useServer();
    const { user } = open("#/jobs");
    const [like] = server.state.jobs;
    if (!like) throw new Error("no job");
    const link = "https://bakery.example.org/jobs";
    const old = { title: "Cashier", company: "Bakery", url: link, description: "Old text" };
    server.state.jobs.push({ ...like, ...old, id: 6_000, source: "added", application_id: 4 });
    const text = () => server.state.jobs.find((job) => job.id === 6_000)?.description;
    await user.click(await screen.findByRole("button", { name: m.addJob.open }));
    await user.click(screen.getByRole("button", { name: m.addJob.noLink }));
    await user.type(screen.getByLabelText(new RegExp(m.addJob.url)), link);
    await user.type(screen.getByLabelText(m.addJob.text), "New text");
    const title = screen.getByLabelText(m.addJob.jobTitle);
    await user.clear(title);
    await user.type(title, "Cashier");
    await user.type(screen.getByLabelText(m.addJob.company), "Bakery");
    const add = screen.getByRole("button", { name: m.addJob.add });
    await user.click(add);
    const question = within(await screen.findByRole("dialog", { name: m.addJob.sameTitle }));
    expect(question.getByText(/Cashier at Bakery already/)).toBeVisible();
    await user.click(question.getByRole("button", { name: m.common.cancel }));
    expect(text()).toBe("Old text");
    await user.click(add);
    await user.click(await screen.findByRole("button", { name: m.addJob.replace }));
    expect(await screen.findByText("Replaced the text of Cashier.")).toBeVisible();
    await waitFor(() => expect(text()).toBe("New text"));

    const before = server.state.jobs.length;
    await user.click(await screen.findByRole("button", { name: m.addJob.open }));
    await user.click(screen.getByRole("button", { name: m.addJob.noLink }));
    await user.type(screen.getByLabelText(new RegExp(m.addJob.url)), link);
    await user.click(screen.getByLabelText(m.addJob.text));
    await user.paste("Cashier\nWeekends");
    await user.type(screen.getByLabelText(m.addJob.company), "Bakery");
    await user.click(screen.getByRole("button", { name: m.addJob.add }));
    await user.click(await screen.findByRole("button", { name: m.addJob.keepBoth }));
    await waitFor(() => expect(server.state.jobs).toHaveLength(before + 1));
    expect(text()).toBe("New text");
  });

  it("removes one only as the user saw it, and Undo puts it next to a newer one", async () => {
    const server = useServer();
    const { user } = open("#/jobs");
    await user.click(await screen.findByRole("button", { name: m.addJob.open }));
    await user.type(screen.getByLabelText(m.addJob.url), "https://jobs.example.org/7");
    await user.click(screen.getByRole("button", { name: m.addJob.add }));
    await user.click(await screen.findByLabelText(m.addJob.text));
    await user.paste("Night nurse\n\nYou will look after patients.");
    await user.type(screen.getByLabelText(m.addJob.company), "Initech Care");
    await user.click(screen.getByRole("button", { name: m.addJob.add }));
    const remove = async () =>
      user.click(await screen.findByRole("button", { name: m.common.remove }));
    await screen.findByRole("article", { name: m.jobs.detailLabel });
    const added = server.state.jobs.at(-1);
    if (!added) throw new Error("no job");

    server.state.jobs = server.state.jobs.map((job) =>
      job === added ? { ...job, described_at: "2030-01-01T00:00:00Z" } : job,
    );
    await remove();
    expect(await screen.findByText(/changed in another window/)).toBeVisible();
    expect(server.state.jobs.some((job) => job.id === added.id)).toBe(true);

    await waitFor(async () => {
      await remove();
      expect(server.state.jobs.some((job) => job.id === added.id)).toBe(false);
    });
    server.state.jobs.push({ ...added, id: 5_000, description: "Newer text" });
    await user.click(await screen.findByRole("button", { name: m.common.undo }));
    await waitFor(() => expect(server.state.jobs.at(-1)?.description).toBe(added.description));
    const newer = server.state.jobs.find((job) => job.id === 5_000);
    expect(newer?.description).toBe("Newer text");
  });
});
