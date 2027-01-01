import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { m } from "../messages.ts";
import { changes, open, useServer } from "../test/render.tsx";

const column = (stage: string) => {
  const found = document.querySelector<HTMLElement>(`[data-stage="${stage}"]`);
  if (!found) throw new Error(`no column ${stage}`);
  return within(found);
};
const ELECTRICIAN = m.pipeline.moveLabel("Electrician", "Copperline Electric");

describe("moving a card with the keyboard", () => {
  it("opens the menu, moves with the arrows, and keeps the focus on the card", async () => {
    const server = useServer();
    const { user } = open("#/pipeline");
    (await screen.findByRole("button", { name: ELECTRICIAN })).focus();

    await user.keyboard("{Enter}");
    expect(screen.getByRole("menuitemradio", { name: m.stages.applied })).toHaveFocus();
    await user.keyboard("{ArrowDown}{ArrowDown}");
    expect(screen.getByRole("menuitemradio", { name: m.stages.interview })).toHaveFocus();
    await user.keyboard("{Enter}");

    await waitFor(() =>
      expect(column("interview").getByRole("button", { name: ELECTRICIAN })).toHaveFocus(),
    );
    expect(column("applied").queryByText("Electrician")).toBeNull();
    expect(changes(server)).toHaveLength(1);
    expect(changes(server)[0]).toMatchObject({ method: "PUT", body: { stage: "interview" } });
    expect(
      await screen.findByText(m.pipeline.moved("Copperline Electric", m.stages.interview)),
    ).toBeVisible();
  });

  it("reaches a stage by its first letter, and the ends with Home and End", async () => {
    useServer();
    const { user } = open("#/pipeline");
    (await screen.findByRole("button", { name: ELECTRICIAN })).focus();
    await user.keyboard("{ArrowDown}o");
    expect(screen.getByRole("menuitemradio", { name: m.stages.offer })).toHaveFocus();
    await user.keyboard("{End}");
    expect(screen.getByRole("menuitemradio", { name: m.stages.withdrawn })).toHaveFocus();
    await user.keyboard("{Home}");
    expect(screen.getByRole("menuitemradio", { name: m.stages.saved })).toHaveFocus();
  });

  it("changes nothing on Escape", async () => {
    const server = useServer();
    const { user } = open("#/pipeline");
    const button = await screen.findByRole("button", { name: ELECTRICIAN });
    button.focus();
    await user.keyboard("{Enter}{ArrowDown}{Escape}");
    expect(screen.queryByRole("menu")).toBeNull();
    expect(button).toHaveFocus();
    expect(changes(server)).toEqual([]);
  });

  it("can be undone", async () => {
    const server = useServer();
    const { user } = open("#/pipeline");
    (await screen.findByRole("button", { name: ELECTRICIAN })).focus();
    await user.keyboard("{Enter}{ArrowDown}{Enter}");
    await user.click(await screen.findByRole("button", { name: m.common.undo }));
    await waitFor(() => expect(column("applied").getByText("Electrician")).toBeVisible());
    expect(server.state.applications.find((each) => each.id === 4)?.stage).toBe("applied");
  });

  it("keeps notes that were saved after the move when it is undone", async () => {
    const server = useServer();
    const { user } = open("#/pipeline");
    (await screen.findByRole("button", { name: ELECTRICIAN })).focus();
    await user.keyboard("{Enter}{ArrowDown}{Enter}");
    await screen.findByRole("button", { name: m.common.undo });
    await user.click(screen.getByRole("button", { name: "Electrician" }));
    await user.type(screen.getByLabelText(/^Notes/), "New notes");
    await user.click(screen.getByRole("button", { name: m.application.save }));
    await screen.findByText(m.application.saved);
    await user.click(screen.getByRole("button", { name: m.common.undo }));
    await screen.findByText(m.common.undone);
    expect(server.state.applications.find((each) => each.id === 4)).toMatchObject({
      stage: "applied",
      notes: "New notes",
    });
  });

  it("puts the card back when the change is refused", async () => {
    const server = useServer();
    const { user } = open("#/pipeline");
    (await screen.findByRole("button", { name: ELECTRICIAN })).focus();
    server.failNext("/applications/4", 500, { error: "Could not save." });
    await user.keyboard("{Enter}{ArrowDown}{Enter}");
    expect(await screen.findByText("Could not save.")).toBeVisible();
    expect(column("applied").getByText("Electrician")).toBeVisible();
  });
});

it("moves a card that is dropped on another column", async () => {
  const server = useServer();
  open("#/pipeline");
  const card = (await screen.findByText("Electrician")).closest("li");
  const target = document.querySelector('[data-stage="offer"]');
  if (!card || !target) throw new Error("nothing to drag");
  const dataTransfer = { setData: () => {}, effectAllowed: "", dropEffect: "" };
  fireEvent.dragStart(card, { dataTransfer });
  fireEvent.dragOver(target, { dataTransfer });
  fireEvent.drop(target, { dataTransfer });
  await waitFor(() => expect(column("offer").getByText("Electrician")).toBeVisible());
  expect(changes(server)[0]).toMatchObject({ body: { stage: "offer" } });
});

describe("the application panel", () => {
  it("saves notes and the next step", async () => {
    const server = useServer();
    const { user } = open("#/pipeline");
    await user.click(await screen.findByRole("button", { name: "Learning designer" }));
    const panel = within(screen.getByRole("dialog", { name: "Learning designer" }));
    await user.type(panel.getByLabelText(/^Notes/), "Ask about remote days");
    await user.type(panel.getByLabelText(/^What to do next/), "Send portfolio");
    fireEvent.change(panel.getByLabelText(m.application.nextActionOn), {
      target: { value: "2030-01-15" },
    });
    await user.click(panel.getByRole("button", { name: m.application.save }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(
      server.state.applications.find((each) => each.role === "Learning designer"),
    ).toMatchObject({
      notes: "Ask about remote days",
      next_action: "Send portfolio",
      next_action_on: "2030-01-15",
    });
  });

  it("asks before unsaved changes are lost", async () => {
    useServer();
    const { user } = open("#/pipeline");
    await user.click(await screen.findByRole("button", { name: "Learning designer" }));
    await user.type(screen.getByLabelText(/^Notes/), "x");
    await user.click(screen.getByRole("button", { name: m.common.close }));
    const question = screen.getByRole("alertdialog", { name: m.application.discardTitle });
    await user.click(within(question).getByRole("button", { name: m.application.keepEditing }));
    expect(screen.getByLabelText(/^Notes/)).toHaveValue("x");
  });

  it("deletes only after a question", async () => {
    const server = useServer();
    const { user } = open("#/pipeline");
    await user.click(await screen.findByRole("button", { name: "Learning designer" }));
    await user.click(screen.getByRole("button", { name: m.application.delete }));
    expect(changes(server)).toEqual([]);
    const question = screen.getByRole("alertdialog", { name: m.application.deleteTitle });
    await user.click(within(question).getByRole("button", { name: m.application.deleteConfirm }));
    await waitFor(() => expect(screen.queryByText("Learning designer")).toBeNull());
    expect(changes(server)[0]?.method).toBe("DELETE");
  });

  it("explains what is missing in a new application and goes there", async () => {
    const server = useServer();
    const { user } = open("#/pipeline");
    await user.click(await screen.findByRole("button", { name: m.pipeline.add }));
    const panel = within(screen.getByRole("dialog"));
    await user.click(panel.getByRole("button", { name: m.application.create }));
    expect(panel.getByLabelText(m.application.company)).toHaveFocus();
    expect(panel.getByLabelText(m.application.company)).toHaveAccessibleDescription(
      m.application.companyRequired,
    );
    expect(changes(server)).toEqual([]);
  });
});

it("sorts the table and says which way", async () => {
  useServer();
  const { user } = open("#/pipeline?view=table");
  const heading = await screen.findByRole("columnheader", { name: m.pipeline.columns.company });
  await user.click(within(heading).getByRole("button"));
  expect(heading).toHaveAttribute("aria-sort", "ascending");
  expect(screen.getAllByRole("rowheader")[0]).toHaveTextContent("Copperline Electric");
  await user.click(within(heading).getByRole("button"));
  expect(heading).toHaveAttribute("aria-sort", "descending");
  expect(screen.getAllByRole("rowheader")[0]).toHaveTextContent("Tallgrass Insights");
});
