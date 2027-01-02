import { act, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { expect, it, vi } from "vitest";
import { m } from "../messages.ts";
import { Dialog } from "./dialog.tsx";
import { ToastProvider, useNotify } from "./toast.tsx";

function Buttons() {
  const notify = useNotify();
  return (
    <>
      {["Acme was not saved", "Globex was not saved"].map((text) => (
        <button key={text} type="button" onClick={() => notify.problem(text)}>
          Fail: {text}
        </button>
      ))}
      {["B moved", "C moved", "D moved"].map((text) => (
        <button key={text} type="button" onClick={() => notify.say(text)}>
          Say: {text}
        </button>
      ))}
    </>
  );
}

it("keeps every problem until it is closed, and only the newest other messages", async () => {
  const user = userEvent.setup();
  render(
    <ToastProvider>
      <Buttons />
    </ToastProvider>,
  );
  const press = (name: string) => user.click(screen.getByRole("button", { name }));
  const shown = () => screen.queryAllByRole("group").map((each) => each.getAttribute("aria-label"));

  await press("Fail: Acme was not saved");
  await press("Fail: Globex was not saved");
  await press("Say: B moved");
  await press("Say: C moved");
  await press("Say: D moved");
  expect(shown()).toEqual(["Acme was not saved", "Globex was not saved", "C moved", "D moved"]);

  await press("Fail: Acme was not saved");
  expect(shown()).toEqual(["Globex was not saved", "D moved", "Acme was not saved"]);

  const globex = within(screen.getByRole("group", { name: "Globex was not saved" }));
  await user.click(globex.getByRole("button", { name: m.common.dismissMessage }));
  expect(shown()).toEqual(["D moved", "Acme was not saved"]);
});

function Page() {
  const notify = useNotify();
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        Open
      </button>
      {open && (
        <Dialog title="Form" onClose={() => setOpen(false)}>
          <button type="button" onClick={() => notify.say("Copied")}>
            Copy
          </button>
          <button
            type="button"
            onClick={() => {
              notify.say("Saved");
              setOpen(false);
            }}
          >
            Save
          </button>
        </Dialog>
      )}
    </>
  );
}

it("puts each message in an area that was on the page before it", async () => {
  const user = userEvent.setup();
  render(
    <ToastProvider>
      <Page />
    </ToastProvider>,
  );
  const page = screen.getByRole("status");
  await user.click(screen.getByRole("button", { name: "Open" }));
  const dialog = screen.getByRole("dialog");
  const inside = within(dialog).getByRole("status");
  expect(inside).toBeEmptyDOMElement();
  await user.click(screen.getByRole("button", { name: "Copy" }));
  expect(await within(inside).findByText("Copied")).toBeVisible();
  expect(page).toBeEmptyDOMElement();

  await user.click(screen.getByRole("button", { name: "Save" }));
  expect(dialog).not.toBeInTheDocument();
  expect(screen.getByRole("status")).toBe(page);
  expect(within(page).getByText("Saved")).toBeVisible();
});

it("does not start the time of a message again when a dialog opens", () => {
  vi.useFakeTimers();
  try {
    render(
      <ToastProvider>
        <Buttons />
        <Page />
      </ToastProvider>,
    );
    fireEvent.click(screen.getByRole("button", { name: "Say: B moved" }));
    act(() => vi.advanceTimersByTime(4_000));
    fireEvent.click(screen.getByRole("button", { name: "Open" }));
    act(() => vi.advanceTimersByTime(500));
    expect(screen.getByText("B moved")).toBeVisible();
    act(() => vi.advanceTimersByTime(600));
    expect(screen.queryByText("B moved")).toBeNull();
  } finally {
    vi.useRealTimers();
  }
});
