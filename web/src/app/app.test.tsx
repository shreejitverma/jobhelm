import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { resetStore } from "../api/store.ts";
import { addDays, formatFullDay, formatRelativeDay, today } from "../lib/format.ts";
import { setPreference } from "../lib/preferences.ts";
import { m } from "../messages.ts";
import { changes, holdBack, open, useServer } from "../test/render.tsx";

afterEach(() => {
  vi.useRealTimers();
});

const HOUR = 3_600_000;
const hoursAgo = (hours: number) => new Date(Date.now() - hours * HOUR).toISOString();

/** The email was read completely this long ago. */
function checkMail(server: ReturnType<typeof useServer>, hours: number) {
  const last_sync = hoursAgo(hours);
  server.state.lastSync = last_sync;
  server.state.accounts = server.state.accounts.map((each) => ({ ...each, last_sync }));
}

/** Every board was read completely this long ago. */
function readBoards(server: ReturnType<typeof useServer>, hours: number) {
  const last_read = hoursAgo(hours);
  server.state.boards = server.state.boards.map((each) => ({ ...each, last_read, error: null }));
}

/** Nothing is waiting, so the page has to say why. */
function withNothingToDo(server: ReturnType<typeof useServer>) {
  server.state.suggestions = [];
  server.state.applications = [];
}

describe("the first visit", () => {
  it("opens a setup of four steps, and every one can be skipped", async () => {
    const server = useServer("empty");
    const { user } = open("#/");
    for (let step = 1; step <= 4; step += 1) {
      expect(await screen.findByText(m.setup.step(step, 4))).toBeVisible();
      await user.click(await screen.findByRole("button", { name: m.setup.skipStep }));
    }
    expect(await screen.findByRole("heading", { name: m.pages.today })).toBeVisible();
    expect(changes(server)).toEqual([]);
    expect(localStorage.getItem("jobhelm.setupDone")).toBe("true");
  });

  it("uses what the user looks for on Today", async () => {
    const server = useServer("empty");
    const { user } = open("#/");
    await user.type(await screen.findByLabelText(m.looking.text), "nurse");
    await user.click(screen.getByRole("button", { name: m.setup.next }));
    await user.click(
      await screen.findByRole("button", { name: m.boards.watchLabel("Harbourlight Hospitals") }),
    );
    await user.click(await screen.findByRole("button", { name: m.setup.next }));
    await user.click(screen.getByRole("button", { name: m.setup.skipAll }));
    const jobs = await screen.findByRole("list", { name: m.today.newJobsTitle });
    expect(within(jobs).getAllByRole("listitem")).toHaveLength(3);
    // Adding a board reads it, so nothing else has to be asked for.
    expect(changes(server).map(({ path }) => path)).toEqual(["/boards"]);
  });

  it("goes on after a CV was added, and keeps what was typed before", async () => {
    useServer("empty");
    const { user } = open("#/setup");
    await user.type(await screen.findByLabelText(m.looking.text), "nurse");
    const next = () => user.click(screen.getByRole("button", { name: /^(Next|Skip this step)$/ }));
    await next();
    await next();
    const input = await screen.findByLabelText(m.cv.choose, { selector: "input" });
    await user.upload(input, new File(["Ana Ruiz"], "ana.txt"));
    expect(await screen.findByText(m.setup.cvTitle)).toBeVisible();
    await waitFor(() => expect(screen.queryByLabelText(m.cv.choose)).toBeNull());
    expect(window.location.hash).toBe("#/setup");
    await next();
    expect(await screen.findByText(m.setup.mailTitle)).toBeVisible();
    await next();
    window.location.hash = "#/settings";
    expect(await screen.findByLabelText(m.looking.text)).toHaveValue("nurse");
  });

  it("keeps what was typed when the rest is skipped", async () => {
    useServer("empty");
    const { user } = open("#/");
    await user.type(await screen.findByLabelText(m.looking.text), "nurse");
    await user.click(screen.getByRole("button", { name: m.setup.skipAll }));
    expect(await screen.findByText(new RegExp(m.today.newJobsHint("nurse")))).toBeVisible();
  });

  it("forgets the old words when they are cleared in a second setup", async () => {
    useServer();
    setPreference("lookingFor", { text: "nurse", place: "", levels: [], workplaces: [] });
    const { user } = open("#/setup");
    const text = await screen.findByLabelText(m.looking.text);
    expect(text).toHaveValue("nurse");
    await user.clear(text);
    await user.click(screen.getByRole("button", { name: m.setup.skipAll }));
    await screen.findByText(m.today.newJobsTitle);
    expect(screen.queryByText(new RegExp(m.today.newJobsHint("nurse")))).toBeNull();
    expect(localStorage.getItem("jobhelm.lookingFor")).toBe("null");
  });

  it("does not interrupt someone who already has data", async () => {
    useServer();
    open("#/");
    expect(await screen.findByText(m.today.emailsTitle)).toBeVisible();
    expect(window.location.hash).not.toContain("setup");
  });
});

describe("Today", () => {
  it("does not say that there is no news once news has arrived", async () => {
    const server = useServer();
    const waiting = server.state.suggestions.filter((each) => each.application_id !== null);
    const about = server.state.applications.find((each) => each.id === waiting[0]?.application_id);
    if (!about) throw new Error("no message about an application");
    server.state.applications = [
      {
        ...about,
        stage: "applied",
        next_action: "",
        next_action_on: null,
        updated_at: hoursAgo(480),
      },
    ];
    server.state.suggestions = [];
    checkMail(server, 72);
    const { user } = open("#/today");
    expect(await screen.findByText(m.today.staleTitle)).toBeVisible();
    server.state.suggestions = waiting.slice(0, 1);
    // A message that waits counts as news in the overview.
    server.state.applications = [{ ...about, updated_at: hoursAgo(1) }];
    await user.click(await screen.findByRole("button", { name: m.inbox.check }));
    expect(await screen.findByText(m.today.emailsTitle)).toBeVisible();
    await waitFor(() => expect(screen.queryByText(m.today.staleTitle)).toBeNull());
  });

  it("leads to the page where the jobs in other places start", async () => {
    const server = useServer();
    setPreference("lookingFor", { text: "", place: "leeds", levels: [], workplaces: [] });
    const [job] = server.state.jobs.filter((each) => each.title === "Ward nurse, surgery");
    if (!job) throw new Error("no job");
    const posted_on = today();
    server.state.jobs = Array.from({ length: 40 }, (_, index) => ({
      ...job,
      id: 900 + index,
      title: index < 30 ? `Near ${index}` : `Far ${index}`,
      location: index < 30 ? "Leeds" : "York",
      posted_on,
      first_seen: hoursAgo(1),
      application_id: null,
    }));
    const { user } = open("#/today");
    await user.click(await screen.findByRole("link", { name: m.jobs.showMore }));
    expect(await screen.findByRole("link", { name: "Far 30" })).toBeVisible();
  });

  it("counts what needs attention and ticks off an action, with undo", async () => {
    const server = useServer();
    const { user } = open("#/today");
    expect(await screen.findByText(m.today.summary(8))).toBeVisible();
    const action = "Finish the spreadsheet task";
    await user.click(screen.getByRole("button", { name: m.today.dueDoneLabel(action) }));
    expect(await screen.findByText(m.today.summary(7))).toBeVisible();
    await user.click(screen.getByRole("button", { name: m.common.undo }));
    expect(await screen.findByText(m.today.summary(8))).toBeVisible();
    expect(server.state.applications.find((each) => each.id === 1)?.next_action).toBe(action);
  });

  it("moves the focus on when the row it is in is done", async () => {
    useServer();
    const { user } = open("#/today");
    const done = (action: string) => ({ name: m.today.dueDoneLabel(action) });
    (await screen.findByRole("button", done("Confirm the interview time"))).focus();
    await user.keyboard("{Enter}");
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Finish the spreadsheet task" })).toHaveFocus(),
    );
    screen.getByRole("button", done("Finish the spreadsheet task")).focus();
    await user.keyboard("{Enter}");
    await waitFor(() => expect(screen.queryByText(m.today.dueTitle)).toBeNull());
    await waitFor(() => expect(screen.getByRole("main")).toHaveFocus());
  });

  it("works the suggestions out again after an application was changed", async () => {
    const server = useServer();
    const electrician = server.state.applications.find((each) => each.id === 4);
    if (!electrician) throw new Error("no application");
    electrician.next_action = "Call Priya";
    electrician.next_action_on = "2026-01-02";
    const { user } = open("#/today");
    expect(
      await screen.findByText("Move Copperline Electric from Applied to Interview"),
    ).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Call Priya" }));
    await user.selectOptions(screen.getByLabelText(m.application.stage), "offer");
    await user.click(screen.getByRole("button", { name: m.application.save }));
    expect(
      await screen.findByText(m.inbox.suggestNone("Copperline Electric", m.stages.offer)),
    ).toBeVisible();
  });

  it("does not say there are no new jobs when no board is watched", async () => {
    const server = useServer();
    server.state.boards = [];
    const { user } = open("#/today");
    await user.click(await screen.findByRole("button", { name: m.refresh.button }));
    expect(await screen.findByText(m.refresh.noBoards)).toBeVisible();
    expect(screen.queryByText(m.refresh.finished(0))).toBeNull();
  });

  it("does not say all is done while the email was never checked", async () => {
    const server = useServer();
    server.state.suggestions = [];
    server.state.applications = [];
    server.state.accounts = server.state.accounts.map((each) => ({ ...each, last_sync: null }));
    open("#/today");
    expect(await screen.findByText(m.today.mailUnread)).toBeVisible();
    expect(screen.queryByText(new RegExp(m.today.allClear))).toBeNull();
  });

  it("counts a check of the email for 24 hours, and then offers another", async () => {
    const server = useServer();
    withNothingToDo(server);
    readBoards(server, 1);
    checkMail(server, 23);
    const first = open("#/today");
    expect(await screen.findByText(new RegExp(m.today.allClear))).toBeVisible();
    first.unmount();

    checkMail(server, 25);
    resetStore();
    const { user } = open("#/today");
    const old = m.inbox.oldTitle(formatRelativeDay(hoursAgo(25)));
    expect(await screen.findByText(old)).toBeVisible();
    expect(screen.queryByText(new RegExp(m.today.allClear))).toBeNull();
    await user.click(screen.getByRole("button", { name: m.inbox.check }));
    expect(await screen.findByText(new RegExp(m.today.allClear))).toBeVisible();
  });

  it("counts a read of the boards for 48 hours, and then offers another", async () => {
    const server = useServer();
    withNothingToDo(server);
    server.state.jobs = [];
    readBoards(server, 47);
    const first = open("#/today");
    expect(await screen.findByText(m.today.noNewJobs)).toBeVisible();
    first.unmount();

    readBoards(server, 24 * 6);
    resetStore();
    open("#/today");
    const old = m.boards.oldTitle(formatRelativeDay(hoursAgo(24 * 6)));
    expect(await screen.findByText(old)).toBeVisible();
    expect(screen.queryByText(m.today.noNewJobs)).toBeNull();
    expect(screen.queryByText(new RegExp(m.today.allClear))).toBeNull();
    expect(screen.getAllByRole("button", { name: m.refresh.button }).length).toBeGreaterThan(0);
  });

  it("says how old the boards are beside the jobs it does show", async () => {
    const server = useServer();
    readBoards(server, 24 * 3);
    open("#/today");
    await screen.findByRole("list", { name: m.today.newJobsTitle });
    const old = m.boards.oldTitle(formatRelativeDay(hoursAgo(24 * 3)));
    expect(screen.getByText(new RegExp(old))).toBeVisible();
  });

  it("follows the date, and loads old data again when the window gets the focus", async () => {
    vi.useFakeTimers({ toFake: ["Date"] });
    const server = useServer();
    const due = server.state.applications.find((each) => each.next_action_on === null);
    if (!due) throw new Error("no application");
    due.next_action = "Ring the school";
    due.next_action_on = addDays(today(), 1);
    open("#/today");
    expect(await screen.findByText(formatFullDay(today()))).toBeVisible();
    await screen.findByText(m.today.dueTitle);
    expect(screen.queryByText("Ring the school")).toBeNull();

    vi.setSystemTime(Date.now() + 24 * HOUR);
    fireEvent.focus(window);
    expect(await screen.findByText(formatFullDay(today()))).toBeVisible();
    expect(await screen.findByText("Ring the school")).toBeVisible();
  });

  it("leads to the one email that was chosen, and not to the top of the page", async () => {
    useServer();
    const { user } = open("#/today");
    await user.click(await screen.findByRole("link", { name: /^Looks like a test or task/ }));
    const email = await screen.findByRole("listitem", { name: "Next step: short online exercise" });
    await waitFor(() => expect(email).toHaveFocus());
  });

  it("leads to the one job that was chosen", async () => {
    useServer();
    const { user } = open("#/today");
    const jobs = within(await screen.findByRole("list", { name: m.today.newJobsTitle }));
    await user.click(jobs.getByRole("link", { name: "Software engineer" }));
    await waitFor(() =>
      expect(screen.getByRole("heading", { level: 2, name: "Software engineer" })).toHaveFocus(),
    );
  });

  it("says how many new jobs are in other places", async () => {
    useServer();
    setPreference("lookingFor", { text: "", place: "leeds", levels: [], workplaces: [] });
    open("#/today");
    const more = await screen.findByText(/look like they are in other places/);
    expect(within(more).getByRole("link", { name: m.jobs.showMore })).toHaveAttribute(
      "href",
      expect.stringContaining("elsewhere=true"),
    );
  });

  it("gives the reason when the last email check failed", async () => {
    const server = useServer();
    server.state.mailFailures = [
      { address: "robin.ashdown@mail.example", folder: null, error: "The password was refused." },
    ];
    open("#/today");
    expect(await screen.findByText(/The password was refused\./)).toBeVisible();
  });

  it("says so when it does not know the place that was asked for", async () => {
    useServer();
    setPreference("lookingFor", { text: "", place: "Qwertyville", levels: [], workplaces: [] });
    open("#/today");
    expect(await screen.findByText(m.jobs.placeUnknown("Qwertyville"))).toBeVisible();
  });

  it("shows jobs that state no level after the ones at the level asked for", async () => {
    const server = useServer();
    setPreference("lookingFor", { text: "", place: "", levels: ["senior"], workplaces: [] });
    const silent = server.state.jobs.find((each) => each.title === "Home care assistant");
    if (!silent) throw new Error("no job");
    for (const job of server.state.jobs) job.level ??= "entry";
    silent.level = null;
    open("#/today");
    const jobs = within(await screen.findByRole("list", { name: m.today.newJobsTitle }));
    const rows = jobs.getAllByRole("listitem");
    expect(rows.at(-1)).toHaveTextContent("Home care assistant");
    expect(rows.at(-1)).toHaveTextContent(m.jobs.levelUnstated);
    expect(rows[0]).not.toHaveTextContent(m.jobs.levelUnstated);
  });

  it("leaves out jobs that are already in the pipeline", async () => {
    useServer();
    open("#/today");
    const jobs = within(await screen.findByRole("list", { name: m.today.newJobsTitle }));
    expect(jobs.getByText("Software engineer")).toBeVisible();
    expect(jobs.queryByText("Ward nurse, surgery")).toBeNull();
  });
});

it("says when JobHelm stops answering, and recovers", async () => {
  useServer();
  const working = globalThis.fetch;
  vi.stubGlobal("fetch", async () => {
    throw new TypeError("Failed to fetch");
  });
  const { user } = open("#/insights");
  expect(await screen.findByText(m.app.unreachable)).toBeVisible();
  vi.stubGlobal("fetch", working);
  const notice = screen.getByText(m.app.unreachable).parentElement;
  if (!notice) throw new Error("no notice");
  await user.click(within(notice).getByRole("button", { name: m.common.retry }));
  expect(await screen.findByText(m.insights.funnelTitle)).toBeVisible();
  await waitFor(() => expect(screen.queryByText(m.app.unreachable)).toBeNull());
});

it("asks JobHelm again when nothing on the page is waiting for an answer", async () => {
  const server = useServer();
  const working = globalThis.fetch;
  const { user } = open("#/settings?section=look");
  await screen.findByRole("radio", { name: m.look.light });
  await waitFor(() => expect(server.requests.length).toBeGreaterThan(3));
  vi.stubGlobal("fetch", async () => {
    throw new TypeError("Failed to fetch");
  });
  window.location.hash = "#/insights";
  await screen.findByText(m.app.unreachable);
  window.location.hash = "#/settings?section=look";
  await screen.findByRole("radio", { name: m.look.light });
  const retry = () =>
    within(screen.getByText(m.app.unreachable).parentElement as HTMLElement).getByRole("button", {
      name: m.common.retry,
    });
  await user.click(retry());
  expect(screen.getByText(m.app.unreachable)).toBeVisible();
  vi.stubGlobal("fetch", working);
  await user.click(retry());
  await waitFor(() => expect(screen.queryByText(m.app.unreachable)).toBeNull());
});

describe("Settings", () => {
  it("shows steps for the provider in the address, and never keeps the password", async () => {
    const server = useServer();
    const { user } = open("#/settings?section=mail");
    await user.type(await screen.findByLabelText(m.mail.address), "sam@icloud.com");
    expect(
      screen.getByRole("heading", { name: m.mail.howTo(m.mail.providers.icloud.name) }),
    ).toBeVisible();
    await user.type(screen.getByLabelText(m.mail.password), "wrong");
    await user.click(screen.getByRole("button", { name: m.mail.connect }));
    expect(await screen.findByRole("alert")).toHaveTextContent("did not accept that password");
    await user.clear(screen.getByLabelText(m.mail.password));
    await user.type(screen.getByLabelText(m.mail.password), "abcd efgh");
    await user.click(screen.getByRole("button", { name: m.mail.connect }));
    await waitFor(() => expect(screen.getByLabelText(m.mail.password)).toHaveValue(""));
    expect(server.state.accounts.map((each) => each.address)).toContain("sam@icloud.com");
    expect(JSON.stringify({ ...localStorage })).not.toContain("abcd");
  });

  it("never sends one provider's password to the server typed for another", async () => {
    const server = useServer();
    const { user } = open("#/settings?section=mail");
    const connect = async (password: string) => {
      await user.type(screen.getByLabelText(/^(App p|P)assword$/), password);
      await user.click(screen.getByRole("button", { name: m.mail.connect }));
      await waitFor(() => expect(screen.getByLabelText(m.mail.address)).toHaveValue(""));
    };
    await user.click(await screen.findByRole("radio", { name: m.mail.otherProvider }));
    await user.type(screen.getByLabelText(m.mail.address), "sam@work.example");
    await user.type(screen.getByLabelText(/^Server name/), "imap.work.example");
    await user.type(screen.getByLabelText(/^Port/), "1993");
    await connect("work password");
    expect(screen.getByLabelText(/^Server name/)).toHaveValue("");

    // Typed again, and then the address turns out to be at a provider JobHelm knows.
    await user.type(screen.getByLabelText(/^Server name/), "imap.work.example");
    await user.type(screen.getByLabelText(/^Port/), "no port");
    await user.type(screen.getByLabelText(m.mail.address), "sam@gmail.com");
    await connect("abcd efgh");
    expect(changes(server).map(({ body }) => body)).toEqual([
      {
        address: "sam@work.example",
        password: "work password",
        host: "imap.work.example",
        port: 1993,
      },
      { address: "sam@gmail.com", password: "abcd efgh" },
    ]);
  });

  it("keeps what is typed while an earlier request is still running", async () => {
    useServer();
    const { user } = open("#/settings?section=boards");
    const link = await screen.findByLabelText(m.boards.url);
    await user.type(link, "https://careers.maplewood.example/jobs");
    let release = holdBack((path, method) => method === "POST" && path === "/api/boards");
    await user.click(screen.getByRole("button", { name: m.boards.add }));
    await user.clear(link);
    await user.type(link, "https://next.example");
    release();
    expect(await screen.findByText(m.boards.added("careers.maplewood.example"))).toBeVisible();
    expect(link).toHaveValue("https://next.example");

    await user.click(screen.getByRole("link", { name: m.settings.sections.mail }));
    const address = await screen.findByLabelText(m.mail.address);
    await user.type(address, "sam@gmail.com");
    await user.type(screen.getByLabelText(m.mail.password), "abcd");
    release = holdBack((path, method) => method === "POST" && path === "/api/mail/accounts");
    await user.click(screen.getByRole("button", { name: m.mail.connect }));
    await user.clear(address);
    await user.type(address, "other@gmail.com");
    release();
    expect(await screen.findByText(m.mail.connected("sam@gmail.com"))).toBeVisible();
    expect(address).toHaveValue("other@gmail.com");
    expect(screen.getByLabelText(m.mail.password)).toHaveValue("");
  });

  it("is honest that Outlook cannot be connected", async () => {
    useServer();
    const { user } = open("#/settings?section=mail");
    const address = await screen.findByLabelText(m.mail.address);
    await user.type(address, "sam@outlook.com");
    // Read out at once, and the field that was being typed in is still there.
    expect(screen.getByRole("alert")).toHaveTextContent(m.mail.outlookTitle);
    expect(address).toHaveFocus();
    expect(screen.queryByRole("button", { name: m.mail.connect })).toBeNull();
    // It was the start of another address.
    await user.type(address, "munity.example");
    expect(address).toHaveValue("sam@outlook.community.example");
    expect(screen.getByRole("button", { name: m.mail.connect })).toBeVisible();
    expect(screen.getByLabelText(m.mail.password)).toBeVisible();
  });

  it("explains a link that cannot be watched", async () => {
    useServer();
    const { user } = open("#/settings?section=boards");
    await user.click(await screen.findByText(m.boards.notFound));
    await user.type(screen.getByLabelText(m.boards.url), "https://www.linkedin.com/company/x");
    await user.click(screen.getByRole("button", { name: m.boards.add }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      /LinkedIn and Indeed do not allow this\. Look/,
    );
  });

  it("says plainly when Recruitee has closed its job pages, and what to do", async () => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date(2027, 1, 9, 12));
    const server = useServer();
    const board = server.state.boards.find((each) => each.key === "recruitee:larkspur");
    if (!board) throw new Error("no board");
    board.service = "Recruitee";
    board.error = "larkspur.recruitee.com refused to share this board; it may no longer be public.";
    const before = open("#/settings?section=boards");
    expect(await screen.findByText(new RegExp(board.error))).toBeVisible();
    expect(screen.queryByText(new RegExp(m.boards.recruiteeClosed))).toBeNull();
    before.unmount();

    vi.setSystemTime(new Date(2027, 1, 10, 12));
    open("#/settings?section=boards");
    const row = (await screen.findByText(new RegExp(m.boards.recruiteeClosed))).closest("li");
    const paste = within(row as HTMLElement).getByRole("link", { name: m.boards.pasteJob });
    expect(paste).toHaveAttribute("href", "#/jobs?add=true");
  });

  it("does not say that a board was not read when it was read in part", async () => {
    const server = useServer();
    const [board] = server.state.boards;
    if (!board) throw new Error("no board");
    board.error = "Only 200 of its 300 jobs could be read.";
    open("#/settings?section=boards");
    const row = (await screen.findByText(/Only 200 of its 300/)).closest("li");
    expect(row).toHaveTextContent(/could not be read in full/i);
  });

  it("finds any employer by name, and follows it", async () => {
    const server = useServer();
    const { user } = open("#/settings?section=boards");
    await user.type(await screen.findByLabelText(m.boards.find), "northquay");
    await user.click(
      await screen.findByRole("button", { name: m.boards.watchLabel("Northquay Energy") }),
    );
    await screen.findByRole("button", { name: m.boards.unwatchLabel("Northquay Energy") });
    expect(server.state.boards.at(-1)?.key).toBe("greenhouse:northquay");
    await user.type(screen.getByLabelText(m.boards.find), "zzz");
    expect(await screen.findByText(m.boards.noneFound("northquayzzz"))).toBeVisible();
  });

  it("asks for the key again when the address of the AI service changes", async () => {
    const server = useServer();
    const { user } = open("#/settings?section=ai");
    await user.click(await screen.findByRole("radio", { name: m.ai.compatible }));
    await user.type(screen.getByLabelText(m.ai.baseUrl), "http://localhost:11434/v1");
    await user.type(screen.getByLabelText(m.ai.model), "llama3.1");
    await user.type(screen.getByLabelText(/^API key/), "secret");
    await user.click(screen.getByRole("button", { name: m.common.save }));
    expect(await screen.findByText(m.ai.keySaved)).toBeVisible();
    expect(screen.getByLabelText(/^API key/)).toHaveValue("");
    await user.type(screen.getByLabelText(m.ai.baseUrl), "x");
    expect(screen.queryByText(m.ai.keySaved)).toBeNull();
    expect(server.ai.has_key).toBe(true);
  });

  it("knows the address of the AI service with a slash at its end", async () => {
    const server = useServer();
    const { user } = open("#/settings?section=ai");
    await user.click(await screen.findByRole("radio", { name: m.ai.compatible }));
    await user.type(screen.getByLabelText(m.ai.baseUrl), "http://localhost:11434/v1/");
    await user.type(screen.getByLabelText(m.ai.model), "llama3.1");
    await user.type(screen.getByLabelText(/^API key/), "secret");
    await user.click(screen.getByRole("button", { name: m.common.save }));
    expect(await screen.findByText(m.ai.keySaved)).toBeVisible();
    expect(server.ai.base_url).toBe("http://localhost:11434/v1");
    await user.type(screen.getByLabelText(m.ai.baseUrl), "/");
    expect(screen.getByText(m.ai.keySaved)).toBeVisible();
  });

  it("switches the theme and remembers it", async () => {
    useServer();
    const { user } = open("#/settings?section=look");
    await user.click(await screen.findByRole("radio", { name: m.look.light }));
    expect(document.documentElement.dataset.theme).toBe("light");
    expect(localStorage.getItem("jobhelm.theme")).toBe('"light"');
  });
});

describe("quitting", () => {
  it("asks first while boards are being read, and then says how to come back", async () => {
    const server = useServer();
    const { user } = open("#/settings?section=boards");
    await user.click(await screen.findByRole("button", { name: m.refresh.button }));
    await user.click(screen.getByRole("button", { name: m.quit.button }));
    const question = within(await screen.findByRole("alertdialog"));
    expect(question.getByText(/still checking your job boards/)).toBeVisible();
    await user.click(question.getByRole("button", { name: m.quit.anyway }));
    expect(await screen.findByRole("heading", { name: m.quit.stopped })).toHaveFocus();
    expect(screen.getByText(m.quit.again)).toBeVisible();
    expect(changes(server).at(-1)).toMatchObject({ path: "/quit", body: { anyway: true } });
  });
});
