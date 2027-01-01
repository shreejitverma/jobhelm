import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it } from "vitest";
import { m } from "../messages.ts";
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
