import { screen, within } from "@testing-library/react";
import { expect, it } from "vitest";
import { m } from "../messages.ts";
import type { MockServer } from "../mock/server.ts";
import { open, useServer } from "../test/render.tsx";

const WARNING =
  "JobHelm could not remove an old password. To remove it yourself, look for JobHelm.";

/** Adds the warning that a password stayed behind to the answer of a change. */
function leaveBehind(server: MockServer, path: string) {
  const { handle } = server;
  server.handle = async (url, init) => {
    const answer = await handle(url, init);
    if (url.pathname !== `/api${path}` || (init.method ?? "GET") === "GET") return answer;
    return new Response(JSON.stringify({ ...(await answer.json()), warning: WARNING }));
  };
}

it("says that a password stayed behind when an email account is connected", async () => {
  const server = useServer();
  leaveBehind(server, "/mail/accounts");
  const { user } = open("#/settings?section=mail");
  await user.type(await screen.findByLabelText(m.mail.address), "sam@gmail.com");
  await user.type(screen.getByLabelText(m.mail.password), "abcd");
  await user.click(screen.getByRole("button", { name: m.mail.connect }));
  expect(await screen.findByText(WARNING)).toBeVisible();
});

it("says that a key stayed behind when AI is turned off", async () => {
  const server = useServer();
  server.ai = { ...server.ai, provider: "anthropic", model: "claude-opus-5-6", has_key: true };
  leaveBehind(server, "/ai");
  const { user } = open("#/settings?section=ai");
  await user.click(await screen.findByRole("radio", { name: m.ai.off }));
  await user.click(screen.getByRole("button", { name: m.common.save }));
  expect(await screen.findByText(WARNING)).toBeVisible();
});

it("says that one stayed behind at the end of a restore", async () => {
  const server = useServer();
  leaveBehind(server, "/restore");
  const { user } = open("#/settings?section=data");
  const input = await screen.findByLabelText(m.backup.chooseFile, { selector: "input" });
  await user.upload(input, new File(["x"], "jobhelm-backup.db"));
  const question = within(await screen.findByRole("alertdialog"));
  await user.click(question.getByRole("button", { name: m.backup.restore }));
  const done = within(await screen.findByRole("dialog", { name: m.backup.doneTitle }));
  expect(done.getByText(WARNING)).toBeVisible();
});
