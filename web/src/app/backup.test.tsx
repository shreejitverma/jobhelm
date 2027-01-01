import { screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { m } from "../messages.ts";
import { holdBack, open, useServer } from "../test/render.tsx";

const restore = async (user: ReturnType<typeof open>["user"]) => {
  const input = await screen.findByLabelText(m.backup.chooseFile, { selector: "input" });
  await user.upload(input, new File(["x"], "jobhelm-backup.db"));
  const question = within(await screen.findByRole("alertdialog"));
  await user.click(question.getByRole("button", { name: m.backup.restore }));
  return within(await screen.findByRole("dialog", { name: m.backup.doneTitle }));
};

it("says what has to be connected again after a restore, why, and where", async () => {
  const server = useServer();
  server.ai = { ...server.ai, provider: "anthropic", model: "claude-opus-5-6", has_key: true };
  const { user } = open("#/settings?section=data");
  const done = await restore(user);
  expect(done.getByText(m.backup.reconnectWhy)).toBeVisible();
  const address = "robin.ashdown@mail.example";
  expect(done.getByText(address)).toBeVisible();
  expect(done.getByRole("button", { name: m.backup.connectLabel(address) })).toBeVisible();
  expect(done.getByRole("button", { name: m.backup.connectLabel(m.backup.ai) })).toBeVisible();
});

it("says nothing about that when nothing was connected", async () => {
  const server = useServer();
  server.state.accounts = [];
  const { user } = open("#/settings?section=data");
  const done = await restore(user);
  expect(done.queryByText(m.backup.reconnectWhy)).toBeNull();
});

it("still shows the other one after a click on the first", async () => {
  useServer("empty");
  open("#/settings?section=mail&again=sam@mail.example,ai");
  const note = within(await screen.findByRole("region", { name: m.backup.reconnectTitle }));
  expect(note.getByRole("link", { name: m.settings.sections.ai })).toHaveAttribute(
    "href",
    "#/settings?section=ai&again=sam%40mail.example%2Cai",
  );
});

it("names each mail account until that one is connected", async () => {
  const server = useServer();
  const connected = server.state.accounts[0]?.address;
  open(`#/settings?section=mail&again=${connected},second@mail.example`);
  const note = within(await screen.findByRole("region", { name: m.backup.reconnectTitle }));
  expect(note.getByRole("link", { name: "second@mail.example" })).toBeVisible();
  expect(note.getAllByRole("link")).toHaveLength(1);
});

describe("while a backup is being brought back", () => {
  const start = async () => {
    const server = useServer();
    const { user } = open("#/settings?section=data");
    const input = await screen.findByLabelText(m.backup.chooseFile, { selector: "input" });
    await user.upload(input, new File(["x"], "jobhelm-backup.db"));
    const question = within(await screen.findByRole("alertdialog"));
    const release = holdBack((path) => path === "/api/restore");
    await user.click(question.getByRole("button", { name: m.backup.restore }));
    return { server, user, question, release };
  };

  it("keeps the question open", async () => {
    const { user, question, release } = await start();
    await user.click(question.getByRole("button", { name: m.common.cancel }));
    await user.keyboard("{Escape}");
    expect(screen.getByRole("alertdialog")).toBeVisible();
    release();
    expect(await screen.findByRole("dialog", { name: m.backup.doneTitle })).toBeVisible();
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it("shows how it ended on another page too", async () => {
    const { release } = await start();
    window.location.hash = "#/insights";
    await screen.findByText(m.insights.funnelTitle);
    release();
    const done = within(await screen.findByRole("dialog", { name: m.backup.doneTitle }));
    expect(done.getByText(/jobhelm-before-restore/)).toBeVisible();
  });

  it("shows on another page why it failed", async () => {
    const { server, release } = await start();
    server.failNext("/restore", 500, { error: "The disk is full." });
    window.location.hash = "#/insights";
    await screen.findByText(m.insights.funnelTitle);
    release();
    expect(await screen.findByText("The disk is full.")).toBeVisible();
  });
});

it("says in which year a backup last changed", async () => {
  const server = useServer();
  const real = server.handle;
  server.handle = async (url, init) => {
    const answer = await real(url, init);
    if (!url.pathname.endsWith("/restore/check")) return answer;
    return Response.json({ ...(await answer.json()), last_change: "2021-06-15T12:00:00Z" });
  };
  const { user } = open("#/settings?section=data");
  const input = await screen.findByLabelText(m.backup.chooseFile, { selector: "input" });
  await user.upload(input, new File(["x"], "jobhelm-backup.db"));
  expect(await screen.findByRole("alertdialog")).toHaveTextContent(/2021/);
});

it("shows that a backup is being made, and why it failed", async () => {
  const server = useServer();
  URL.createObjectURL = vi.fn(() => "blob:backup");
  const { user } = open("#/settings?section=data");
  const button = await screen.findByRole("button", { name: m.backup.save });
  const release = holdBack((path) => path === "/api/backup");
  await user.click(button);
  expect(button).toHaveTextContent(m.backup.saving);
  release();
  expect(await screen.findByText(m.backup.saved)).toBeVisible();
  server.failNext("/backup", 500, { error: "The disk is full." });
  await user.click(button);
  expect(await screen.findByText("The disk is full.")).toBeVisible();
});
