import { screen, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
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
  open("#/settings?section=mail&again=mail,ai");
  const note = within(await screen.findByRole("region", { name: m.backup.reconnectTitle }));
  expect(note.getByRole("link", { name: m.settings.sections.ai })).toHaveAttribute(
    "href",
    "#/settings?section=ai&again=mail%2Cai",
  );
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
