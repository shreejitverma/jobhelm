import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { m } from "../messages.ts";
import { changes, holdBack, open, useServer } from "../test/render.tsx";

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

  it("keeps what was typed when the rest is skipped", async () => {
    useServer("empty");
    const { user } = open("#/");
    await user.type(await screen.findByLabelText(m.looking.text), "nurse");
    await user.click(screen.getByRole("button", { name: m.setup.skipAll }));
    expect(await screen.findByText(new RegExp(m.today.newJobsHint("nurse")))).toBeVisible();
  });

  it("does not interrupt someone who already has data", async () => {
    useServer();
    open("#/");
    expect(await screen.findByText(m.today.emailsTitle)).toBeVisible();
    expect(window.location.hash).not.toContain("setup");
  });
});

describe("Today", () => {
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
    await user.type(await screen.findByLabelText(m.mail.address), "sam@outlook.com");
    expect(screen.getByText(m.mail.outlookTitle)).toBeVisible();
    expect(screen.queryByRole("button", { name: m.mail.connect })).toBeNull();
  });

  it("explains a link that cannot be watched", async () => {
    useServer();
    const { user } = open("#/settings?section=boards");
    await user.click(await screen.findByText(m.boards.notFound));
    await user.type(screen.getByLabelText(m.boards.url), "https://www.linkedin.com/company/x");
    await user.click(screen.getByRole("button", { name: m.boards.add }));
    expect(await screen.findByText(/LinkedIn and Indeed do not allow this\. Look/)).toBeVisible();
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
