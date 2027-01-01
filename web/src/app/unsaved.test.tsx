import { screen, waitFor } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { m } from "../messages.ts";
import { changes, open, useServer } from "../test/render.tsx";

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
