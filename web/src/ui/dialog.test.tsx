import { fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { expect, it } from "vitest";
import { m } from "../messages.ts";
import { Dialog, useUnsaved } from "./dialog.tsx";

function Form() {
  const [text, setText] = useState("");
  const [open, setOpen] = useState(true);
  const unsaved = useUnsaved(text !== "", () => setOpen(false));
  if (!open) return <p>Closed</p>;
  return (
    <Dialog title="Form" onClose={unsaved.close}>
      <input aria-label="Text" value={text} onChange={(event) => setText(event.target.value)} />
      <a {...unsaved.link("jobs", { job: 5 })}>Job</a>
      {unsaved.question}
    </Dialog>
  );
}

const question = () => screen.queryByRole("alertdialog", { name: m.application.discardTitle });

it("asks on every Escape while there is typed text, and never loses it", async () => {
  const user = userEvent.setup();
  render(<Form />);
  await user.type(screen.getByLabelText("Text"), "typed");
  for (let round = 0; round < 3; round += 1) {
    await user.keyboard("{Escape}");
    expect(question()).toBeVisible();
    await user.keyboard("{Escape}");
    expect(question()).toBeNull();
    expect(screen.getByLabelText("Text")).toHaveValue("typed");
  }
});

it("opens again and asks when the browser closed it without asking", async () => {
  const user = userEvent.setup();
  render(<Form />);
  await user.type(screen.getByLabelText("Text"), "typed");
  const dialog = screen.getByRole<HTMLDialogElement>("dialog");
  dialog.removeAttribute("open");
  fireEvent(dialog, new Event("close"));
  expect(dialog).toHaveAttribute("open");
  expect(question()).toBeVisible();
  expect(screen.getByLabelText("Text")).toHaveValue("typed");
});

it("stays open when a late event says that it was closed before", () => {
  render(<Form />);
  const dialog = screen.getByRole("dialog");
  fireEvent(dialog, new Event("close"));
  expect(dialog).toBeVisible();
  expect(screen.queryByText("Closed")).toBeNull();
});

it("asks before a link leaves typed text, and follows it after that", async () => {
  const user = userEvent.setup();
  render(<Form />);
  await user.type(screen.getByLabelText("Text"), "typed");
  await user.click(screen.getByRole("link", { name: "Job" }));
  expect(question()).toBeVisible();
  expect(window.location.hash).toBe("");
  await user.click(screen.getByRole("button", { name: m.application.discard }));
  expect(screen.getByText("Closed")).toBeVisible();
  expect(window.location.hash).toBe("#/jobs?job=5");
});

it("closes without a question when nothing was typed", async () => {
  render(<Form />);
  await userEvent.setup().keyboard("{Escape}");
  expect(screen.getByText("Closed")).toBeVisible();
});
