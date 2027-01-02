import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { invalidate } from "../api/store.ts";
import { m } from "../messages.ts";
import { changes, holdBack, open, useServer } from "../test/render.tsx";

/** True when the browser would ask before it closes or reloads the page. */
const asksBeforeClosing = () => {
  const event = new Event("beforeunload", { cancelable: true });
  window.dispatchEvent(event);
  return event.defaultPrevented;
};
const section = (name: string) => screen.getByRole("link", { name });

describe("forms in Settings", () => {
  it("keep what was typed when another section is opened", async () => {
    useServer();
    const { user } = open("#/settings");
    await user.type(await screen.findByLabelText(m.looking.text), "nurse");

    await user.click(section(m.settings.sections.boards));
    await user.click(await screen.findByText(m.boards.notFound));
    await user.type(screen.getByLabelText(m.boards.url), "https://jobs.example");

    await user.click(section(m.settings.sections.mail));
    await user.type(await screen.findByLabelText(m.mail.address), "sam@icloud.com");
    await user.type(screen.getByLabelText(m.mail.password), "abcd");

    await user.click(section(m.settings.sections.ai));
    await user.click(await screen.findByRole("radio", { name: m.ai.compatible }));
    await user.type(screen.getByLabelText(m.ai.model), "llama3.1");

    await user.click(section(m.settings.sections.looking));
    expect(await screen.findByLabelText(m.looking.text)).toHaveValue("nurse");
    await user.click(section(m.settings.sections.boards));
    // What was typed is in sight, and not folded away.
    expect(await screen.findByLabelText(m.boards.url)).toBeVisible();
    expect(screen.getByLabelText(m.boards.url)).toHaveValue("https://jobs.example");
    await user.click(section(m.settings.sections.mail));
    expect(await screen.findByLabelText(m.mail.address)).toHaveValue("sam@icloud.com");
    expect(screen.getByLabelText(m.mail.password)).toHaveValue("abcd");
    await user.click(section(m.settings.sections.ai));
    expect(await screen.findByLabelText(m.ai.model)).toHaveValue("llama3.1");
    expect(asksBeforeClosing()).toBe(true);
    expect(JSON.stringify([{ ...localStorage }, { ...sessionStorage }])).not.toMatch(
      /abcd|sam@|llama|jobs\.example|nurse/,
    );
  });

  it("have nothing to ask about once they are saved, or are as they were", async () => {
    useServer();
    const { user } = open("#/settings");
    const text = await screen.findByLabelText(m.looking.text);
    await user.type(text, "n");
    expect(asksBeforeClosing()).toBe(true);
    await user.type(text, "{Backspace}");
    expect(asksBeforeClosing()).toBe(false);
    await user.type(text, "nurse");
    await user.click(screen.getByRole("button", { name: m.common.save }));
    expect(asksBeforeClosing()).toBe(false);
    expect(text).toHaveValue("nurse");
  });
});

describe("a form in a panel", () => {
  it("is asked about before the page is reloaded", async () => {
    useServer();
    const { user } = open("#/pipeline");
    await user.click(await screen.findByRole("button", { name: m.pipeline.add }));
    expect(asksBeforeClosing()).toBe(false);
    await user.type(screen.getByLabelText(m.application.company), "Acme");
    expect(asksBeforeClosing()).toBe(true);
    await user.click(screen.getByRole("button", { name: m.common.cancel }));
    await user.click(screen.getByRole("button", { name: m.application.discard }));
    expect(asksBeforeClosing()).toBe(false);
  });
});

it("asks before quitting loses what was typed", async () => {
  const server = useServer();
  const { user } = open("#/settings");
  await user.type(await screen.findByLabelText(m.looking.text), "nurse");
  await user.click(screen.getByRole("button", { name: m.quit.button }));
  expect(await screen.findByRole("alertdialog")).toHaveTextContent(m.quit.unsaved);
  expect(changes(server)).toEqual([]);
  await user.click(screen.getByRole("button", { name: m.quit.anyway }));
  await waitFor(() => expect(screen.getByText(m.quit.stopped)).toBeVisible());
  expect(screen.getByText(/What you had typed and not saved is gone/)).toBeVisible();
  expect(screen.queryByText(m.quit.saved)).toBeNull();
  // The page now says that the tab can be closed, so the browser must not ask.
  expect(asksBeforeClosing()).toBe(false);
});

describe("the button of a message over a form with typed text", () => {
  const question = () => screen.findByRole("alertdialog", { name: m.application.discardTitle });

  it("does not undo an application while its notes are not saved", async () => {
    const server = useServer();
    const before = server.state.applications.length;
    const { user } = open("#/jobs?job=5");
    const detail = await screen.findByRole("article", { name: m.jobs.detailLabel });
    await user.click(within(detail).getByRole("button", { name: m.jobs.save }));
    await user.click(await within(detail).findByRole("button", { name: m.jobs.viewApplication }));
    await user.type(await screen.findByLabelText(/^Notes/), "Ask Imani");

    await user.click(await screen.findByRole("button", { name: m.common.undo }));
    await user.click(
      within(await question()).getByRole("button", { name: m.application.keepEditing }),
    );
    expect(screen.getByLabelText(/^Notes/)).toHaveValue("Ask Imani");
    expect(server.state.applications).toHaveLength(before + 1);

    await user.click(await screen.findByRole("button", { name: m.common.undo }));
    await user.click(within(await question()).getByRole("button", { name: m.application.discard }));
    await waitFor(() => expect(server.state.applications).toHaveLength(before));
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("does not open another application in place of a new one", async () => {
    useServer();
    const { user } = open("#/inbox");
    await user.click((await screen.findAllByRole("button", { name: /^Approve/ }))[0] as Element);
    await screen.findByRole("button", { name: m.inbox.viewApplication });
    const unknown = "Next step: short online exercise";
    await user.click(screen.getByRole("button", { name: m.inbox.chooseLabel(unknown) }));
    await user.click(screen.getByRole("button", { name: m.inbox.addNew }));
    await user.type(screen.getByLabelText(m.application.role), "Baker");

    await user.click(await screen.findByRole("button", { name: m.inbox.viewApplication }));
    await user.click(
      within(await question()).getByRole("button", { name: m.application.keepEditing }),
    );
    expect(screen.getByLabelText(m.application.role)).toHaveValue("Baker");

    await user.click(await screen.findByRole("button", { name: m.inbox.viewApplication }));
    await user.click(within(await question()).getByRole("button", { name: m.application.discard }));
    expect(await screen.findByRole("button", { name: m.application.delete })).toBeVisible();
    expect(asksBeforeClosing()).toBe(false);
  });
});

it("undoes something else in place, and keeps what was typed", async () => {
  const server = useServer();
  const { user } = open("#/jobs?job=5");
  const detail = await screen.findByRole("article", { name: m.jobs.detailLabel });
  await user.click(
    within(detail).getByRole("button", { name: m.jobs.hideLabel("Software engineer") }),
  );
  await screen.findByText(m.jobs.hiddenToast("Software engineer"));
  await user.click(screen.getAllByRole("link", { name: m.pages.pipeline })[0] as Element);
  await user.click(await screen.findByRole("button", { name: m.pipeline.add }));
  await user.type(screen.getByLabelText(m.application.company), "Acme");
  await user.click(await screen.findByRole("button", { name: m.common.undo }));
  expect(await screen.findByText(m.common.undone)).toBeVisible();
  expect(screen.queryByRole("alertdialog")).toBeNull();
  expect(screen.getByLabelText(m.application.company)).toHaveValue("Acme");
  expect(server.state.jobs.find((job) => job.id === 5)?.hidden).toBe(false);
});

it("keeps what was typed about an application that another window deletes", async () => {
  const server = useServer();
  const { user } = open("#/jobs?job=5");
  const detail = await screen.findByRole("article", { name: m.jobs.detailLabel });
  await user.click(within(detail).getByRole("button", { name: m.jobs.save }));
  await user.click(await within(detail).findByRole("button", { name: m.jobs.viewApplication }));
  await user.type(await screen.findByLabelText(/^Notes/), "Ask Imani");
  server.state.applications.pop();
  await invalidate("applications");
  expect(await screen.findByText(m.application.goneWhileTyping)).toBeVisible();
  expect(screen.getByLabelText(/^Notes/)).toHaveValue("Ask Imani");
  expect(screen.getByRole("button", { name: m.application.save })).toBeDisabled();
});

describe("an answer that comes after the page was left", () => {
  const hold = (path: string) =>
    holdBack((asked, method) => method !== "GET" && asked === `/api${path}`);
  const moveOn = async (user: ReturnType<typeof open>["user"]) => {
    await user.click(screen.getByRole("link", { name: m.settings.sections.look }));
  };

  it("says that an email account was not connected", async () => {
    const server = useServer();
    const release = hold("/mail/accounts");
    const { user } = open("#/settings?section=mail");
    await user.type(await screen.findByLabelText(m.mail.address), "sam@gmail.com");
    await user.type(screen.getByLabelText(m.mail.password), "abcd");
    server.failNext("/mail/accounts", 422, { error: "The password is wrong." });
    await user.click(screen.getByRole("button", { name: m.mail.connect }));
    await moveOn(user);
    release();
    expect(await screen.findByText("The password is wrong.")).toBeVisible();
  });

  it("says that an employer could not be added", async () => {
    const server = useServer();
    const release = hold("/boards");
    const { user } = open("#/settings?section=boards");
    await user.click(await screen.findByText(m.boards.notFound));
    await user.type(screen.getByLabelText(m.boards.url), "https://jobs.example");
    server.failNext("/boards", 404, { error: "This page is gone." });
    await user.click(screen.getByRole("button", { name: m.boards.add }));
    await moveOn(user);
    release();
    expect(await screen.findByText("This page is gone.")).toBeVisible();
  });

  it("says that the AI settings were not saved", async () => {
    const server = useServer();
    const release = hold("/ai");
    const { user } = open("#/settings?section=ai");
    await user.click(await screen.findByRole("radio", { name: m.ai.compatible }));
    await user.type(screen.getByLabelText(m.ai.model), "llama3.1");
    await user.type(screen.getByLabelText(m.ai.baseUrl), "http://localhost:11434/v1");
    server.failNext("/ai", 422, { error: "No such service." });
    await user.click(screen.getByRole("button", { name: m.common.save }));
    await moveOn(user);
    release();
    expect(await screen.findByText("No such service.")).toBeVisible();
  });
});

it("keeps a pasted CV in sight after a file was chosen instead", async () => {
  useServer("empty");
  const { user } = open("#/cv");
  await user.click(await screen.findByText(m.cv.pasteInstead));
  await user.type(screen.getByLabelText(m.cv.pasteCvLabel), "Sam Lee, cook");
  const input = screen.getByLabelText(m.cv.choose, { selector: "input" });
  await user.upload(input, new File(["Sam Lee"], "sam.txt"));
  expect(await screen.findByText(m.cv.pastedLeft)).toBeVisible();
  expect(screen.getByLabelText(m.cv.pasteCvLabel)).toHaveValue("Sam Lee, cook");
  expect(asksBeforeClosing()).toBe(true);
  await user.click(screen.getByRole("button", { name: m.cv.pastedDiscard }));
  expect(screen.queryByText(m.cv.pastedLeft)).toBeNull();
  expect(asksBeforeClosing()).toBe(false);
});

it("does not close another application when a save answers late", async () => {
  useServer();
  const { user } = open("#/pipeline");
  const release = holdBack(
    (path, method) => method === "PUT" && path.startsWith("/api/applications"),
  );
  await user.click(await screen.findByRole("button", { name: /^Electrician/ }));
  await user.type(await screen.findByLabelText(/^Notes/), " one");
  await user.click(screen.getByRole("button", { name: m.application.save }));
  await user.keyboard("{Escape}");
  await user.click(await screen.findByRole("button", { name: m.application.discard }));
  await user.click(screen.getByRole("button", { name: /^Learning designer/ }));
  const notes = await screen.findByLabelText(/^Notes/);
  await user.type(notes, " two");
  release();
  expect(await screen.findByText(m.application.saved)).toBeVisible();
  expect(screen.getByLabelText(/^Notes/)).toBe(notes);
  expect((notes as HTMLTextAreaElement).value).toContain(" two");
});

it("says that a note and a person were not saved after the page was left", async () => {
  const server = useServer();
  const { user } = open("#/people");
  const release = holdBack((path, method) => method === "POST" && path === "/api/people");
  await user.click((await screen.findAllByRole("button", { name: m.people.add }))[0] as Element);
  await user.type(screen.getByLabelText(m.people.name), "Lena Moss");
  server.failNext("/people", 500, { error: "The disk is full." });
  await user.click(screen.getByRole("button", { name: m.common.save }));
  window.location.hash = "#/insights";
  await screen.findByText(m.insights.funnelTitle);
  release();
  expect(await screen.findByText("The disk is full.")).toBeVisible();
});

it("drops a typed key when a suggested model is at another address", async () => {
  useServer();
  const { user } = open("#/settings?section=ai");
  await user.click(await screen.findByRole("radio", { name: m.ai.compatible }));
  await user.type(screen.getByLabelText(m.ai.baseUrl), "https://ai.example/v1");
  const key = screen.getByLabelText(new RegExp(m.ai.key));
  await user.type(key, "secret");
  await user.click((await screen.findAllByRole("button", { name: /^Use/ }))[0] as Element);
  expect(screen.getByLabelText(m.ai.baseUrl)).not.toHaveValue("https://ai.example/v1");
  expect(key).toHaveValue("");
});
