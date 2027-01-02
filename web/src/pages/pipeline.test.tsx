import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { Application } from "../api/types.ts";
import { m } from "../messages.ts";
import type { MockServer } from "../mock/server.ts";
import { changes, halfFill, open, useServer } from "../test/render.tsx";

const column = (stage: string) => {
  const found = document.querySelector<HTMLElement>(`[data-stage="${stage}"]`);
  if (!found) throw new Error(`no column ${stage}`);
  return within(found);
};
const stored = (server: MockServer, id: number) =>
  server.state.applications.find((each) => each.id === id);
const changeElsewhere = (server: MockServer, id: number, change: Partial<Application>) => {
  server.state.applications = server.state.applications.map((each) =>
    each.id === id ? { ...each, ...change, updated_at: "2030-01-01T00:00:00Z" } : each,
  );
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

  it("leaves no trace in the history or in Insights when it is undone", async () => {
    const server = useServer();
    const overview = async () => (await fetch("/api/overview")).json();
    const before = await overview();
    const history = server.state.history.get(4);
    const { user } = open("#/pipeline");
    (await screen.findByRole("button", { name: ELECTRICIAN })).focus();
    await user.keyboard("{Enter}o{Enter}");
    await user.click(await screen.findByRole("button", { name: m.common.undo }));
    await screen.findByText(m.common.undone);
    expect(server.state.history.get(4)).toEqual(history);
    const { funnel, rates } = await overview();
    expect({ funnel, rates }).toEqual({ funnel: before.funnel, rates: before.rates });
  });

  it("does not undo a move that another window made again", async () => {
    const server = useServer();
    const { user } = open("#/pipeline");
    (await screen.findByRole("button", { name: ELECTRICIAN })).focus();
    await user.keyboard("{Enter}{ArrowDown}{Enter}");
    const undo = await screen.findByRole("button", { name: m.common.undo });
    const at = "2030-01-01T00:00:00Z";
    const history = [
      ...(server.state.history.get(4) ?? []),
      { from: "assessment", to: "applied", at, by_email: false } as const,
      { from: "applied", to: "assessment", at, by_email: false } as const,
    ];
    server.state.history.set(4, history);
    changeElsewhere(server, 4, {});
    await user.click(undo);
    expect(
      await screen.findByText(m.application.changedElsewhere("Copperline Electric")),
    ).toBeVisible();
    expect(stored(server, 4)?.stage).toBe("assessment");
    expect(server.state.history.get(4)).toEqual(history);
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

  it("saves two quick moves one after the other", async () => {
    const server = useServer();
    const { user } = open("#/pipeline");
    (await screen.findByRole("button", { name: ELECTRICIAN })).focus();
    const working = globalThis.fetch;
    let answer = () => {};
    const held = new Promise<void>((resolve) => {
      answer = resolve;
    });
    vi.stubGlobal("fetch", async (input: string, init?: RequestInit) => {
      if (init?.method === "PUT") await held;
      return working(input, init);
    });
    await user.keyboard("{Enter}{ArrowDown}{Enter}");
    await waitFor(() =>
      expect(column("assessment").getByRole("button", { name: ELECTRICIAN })).toHaveFocus(),
    );
    await user.keyboard("{Enter}{ArrowDown}{Enter}");
    await waitFor(() => expect(column("interview").getByText("Electrician")).toBeVisible());
    answer();
    await screen.findByText(m.pipeline.moved("Copperline Electric", m.stages.interview));
    expect(stored(server, 4)?.stage).toBe("interview");
    expect(screen.queryByText(m.application.changedElsewhere("Copperline Electric"))).toBeNull();
  });

  it("can be followed at once by an edit in the panel", async () => {
    const server = useServer();
    const { user } = open("#/pipeline");
    (await screen.findByRole("button", { name: ELECTRICIAN })).focus();
    const working = globalThis.fetch;
    let answer = () => {};
    const held = new Promise<void>((resolve) => {
      answer = resolve;
    });
    vi.stubGlobal("fetch", async (input: string, init?: RequestInit) => {
      if (init?.method === "PUT") await held;
      return working(input, init);
    });
    await user.keyboard("{Enter}{ArrowDown}{Enter}");
    await user.click(screen.getByRole("button", { name: "Electrician" }));
    answer();
    await screen.findByText(m.pipeline.moved("Copperline Electric", m.stages.assessment));
    await user.type(screen.getByLabelText(/^Notes/), " more");
    await user.click(screen.getByRole("button", { name: m.application.save }));
    await screen.findByText(m.application.saved);
    expect(stored(server, 4)?.stage).toBe("assessment");
    expect(stored(server, 4)?.notes).toContain("more");
  });

  it("does not overwrite what changed in another window", async () => {
    const server = useServer();
    const { user } = open("#/pipeline");
    (await screen.findByRole("button", { name: ELECTRICIAN })).focus();
    changeElsewhere(server, 4, { stage: "offer", notes: "They called" });
    await user.keyboard("{Enter}{ArrowDown}{Enter}");
    expect(
      await screen.findByText(m.application.changedElsewhere("Copperline Electric")),
    ).toBeVisible();
    await waitFor(() => expect(column("offer").getByText("Electrician")).toBeVisible());
    expect(stored(server, 4)).toMatchObject({ stage: "offer", notes: "They called" });
  });

  it("does not undo a later change from another window", async () => {
    const server = useServer();
    const { user } = open("#/pipeline");
    (await screen.findByRole("button", { name: ELECTRICIAN })).focus();
    await user.keyboard("{Enter}{ArrowDown}{Enter}");
    const undo = await screen.findByRole("button", { name: m.common.undo });
    changeElsewhere(server, 4, { stage: "offer" });
    await user.click(undo);
    expect(
      await screen.findByText(m.application.changedElsewhere("Copperline Electric")),
    ).toBeVisible();
    expect(stored(server, 4)?.stage).toBe("offer");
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

it("says that the day is not known when an application was sent without one", async () => {
  const server = useServer();
  changeElsewhere(server, 4, { applied_on: null });
  const { user } = open("#/pipeline");
  await screen.findByRole("button", { name: ELECTRICIAN });
  expect(column("applied").getByText(m.pipeline.sentUnknown)).toBeVisible();
  await user.click(screen.getByText(m.pipeline.table));
  const row = (await screen.findByRole("rowheader", { name: /Copperline Electric/ })).closest("tr");
  expect(row).toHaveTextContent(m.pipeline.dayUnknown);
  expect(row).not.toHaveTextContent(m.pipeline.notSent);
});

it("says nothing about the day of an application that was withdrawn before it was sent", async () => {
  const server = useServer();
  changeElsewhere(server, 4, { applied_on: null, stage: "withdrawn" });
  open("#/pipeline?view=table&finished=true");
  const row = (await screen.findByRole("rowheader", { name: /Copperline Electric/ })).closest("tr");
  expect(row).toHaveTextContent(m.stages.withdrawn);
  expect(row).not.toHaveTextContent(m.pipeline.dayUnknown);
  expect(row).not.toHaveTextContent(m.pipeline.notSent);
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

  it("asks for the next step when only its day is filled in", async () => {
    const server = useServer();
    const { user } = open("#/pipeline");
    await user.click(await screen.findByRole("button", { name: "Learning designer" }));
    const panel = within(screen.getByRole("dialog", { name: "Learning designer" }));
    const day = panel.getByLabelText(m.application.nextActionOn);
    fireEvent.change(day, { target: { value: "2030-01-15" } });
    await user.click(panel.getByRole("button", { name: m.application.save }));
    const step = panel.getByLabelText(/^What to do next/);
    expect(step).toHaveFocus();
    expect(step).toHaveAccessibleDescription(m.application.nextActionRequired);
    expect(day).toHaveValue("2030-01-15");
    expect(changes(server)).toEqual([]);
  });

  describe("when the application changed in another window", () => {
    const conflict = async () => {
      const server = useServer();
      const { user } = open("#/pipeline");
      await user.click(await screen.findByRole("button", { name: "Electrician" }));
      const notes = screen.getByLabelText(/^Notes/);
      await user.clear(notes);
      await user.type(notes, "My notes");
      changeElsewhere(server, 4, {
        stage: "interview",
        notes: "Their notes",
        found_through: "referral",
        worked_there_before: true,
      });
      await user.click(screen.getByRole("button", { name: m.application.save }));
      const note = await screen.findByRole("alert");
      expect(note).toHaveTextContent(m.application.conflictTitle);
      expect(note).toHaveTextContent(m.conflict.now(m.application.notes, "Their notes"));
      expect(note).toHaveTextContent(
        m.conflict.now(m.application.conflictFound, m.foundThrough.referral),
      );
      expect(note).toHaveTextContent(m.conflict.now(m.application.conflictWorked, m.common.yes));
      expect(screen.getByLabelText(/^Notes/)).toHaveValue("My notes");
      expect(screen.getByRole("button", { name: m.application.save })).toBeDisabled();
      expect(stored(server, 4)).toMatchObject({ stage: "interview", notes: "Their notes" });
      return { server, user };
    };

    it("keeps what was typed, and what changed in other fields", async () => {
      const { server, user } = await conflict();
      await user.click(screen.getByRole("button", { name: m.conflict.keepMine }));
      await user.click(screen.getByRole("button", { name: m.application.save }));
      await screen.findByText(m.application.saved);
      expect(stored(server, 4)).toMatchObject({ stage: "interview", notes: "My notes" });
    });

    it("can show the newer version instead", async () => {
      const { server, user } = await conflict();
      await user.click(screen.getByRole("button", { name: m.conflict.useNewer }));
      expect(screen.getByLabelText(/^Notes/)).toHaveValue("Their notes");
      expect(screen.getByLabelText(m.application.stage)).toHaveValue("interview");
      expect(stored(server, 4)?.notes).toBe("Their notes");
    });
  });

  it("asks before Cancel throws away a new application", async () => {
    const server = useServer();
    const { user } = open("#/pipeline");
    await user.click(await screen.findByRole("button", { name: m.pipeline.add }));
    await user.type(screen.getByLabelText(m.application.company), "Acme");
    await user.click(screen.getByRole("button", { name: m.common.cancel }));
    await user.click(screen.getByRole("button", { name: m.application.keepEditing }));
    expect(screen.getByLabelText(m.application.company)).toHaveValue("Acme");
    expect(changes(server)).toEqual([]);
  });

  it("does not count an application that is only saved as sent", async () => {
    const server = useServer();
    const { user } = open("#/pipeline");
    await user.click(await screen.findByRole("button", { name: m.pipeline.add }));
    await user.type(screen.getByLabelText(m.application.company), "Acme");
    await user.type(screen.getByLabelText(m.application.role), "Nurse");
    await user.selectOptions(screen.getByLabelText(m.application.stage), "saved");
    const panel = within(screen.getByRole("dialog"));
    await user.click(panel.getByRole("button", { name: m.application.create }));
    await screen.findByText(m.application.created("Acme"));
    expect(server.state.applications.at(-1)).toMatchObject({ stage: "saved", applied_on: null });
  });

  it("keeps a typed date when the stage goes back to Saved", async () => {
    const server = useServer();
    const { user } = open("#/pipeline");
    await user.click(await screen.findByRole("button", { name: m.pipeline.add }));
    await user.type(screen.getByLabelText(m.application.company), "Acme");
    await user.type(screen.getByLabelText(m.application.role), "Nurse");
    fireEvent.change(screen.getByLabelText(m.application.appliedOn), {
      target: { value: "2026-11-02" },
    });
    await user.selectOptions(screen.getByLabelText(m.application.stage), "saved");
    const panel = within(screen.getByRole("dialog"));
    await user.click(panel.getByRole("button", { name: m.application.create }));
    await screen.findByText(m.application.created("Acme"));
    expect(server.state.applications.at(-1)?.applied_on).toBe("2026-11-02");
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

  it("does not save a date that is only half filled in", async () => {
    const server = useServer();
    const { user } = open("#/pipeline");
    await user.click(await screen.findByRole("button", { name: "Learning designer" }));
    const save = () => user.click(screen.getByRole("button", { name: m.application.save }));
    await user.type(screen.getByLabelText(/^What to do next/), "Call the office");
    const day = screen.getByLabelText(m.application.nextActionOn);
    halfFill(day);
    await save();
    expect(day).toHaveAccessibleDescription(m.dates.unclear);
    expect(day).toHaveFocus();
    expect(changes(server)).toEqual([]);

    halfFill(day, false);
    fireEvent.change(day, { target: { value: "2030-01-15" } });
    await save();
    await screen.findByText(m.application.saved);
    expect(
      server.state.applications.find((each) => each.role === "Learning designer"),
    ).toMatchObject({ next_action: "Call the office", next_action_on: "2030-01-15" });
  });

  it("asks before it closes with a date that is only half filled in", async () => {
    useServer();
    const { user } = open("#/pipeline");
    await user.click(await screen.findByRole("button", { name: "Learning designer" }));
    halfFill(screen.getByLabelText(m.application.appliedOn));
    await user.keyboard("{Escape}");
    expect(screen.getByRole("alertdialog", { name: m.application.discardTitle })).toBeVisible();
  });

  it("does not take a year of two digits for a date", async () => {
    const server = useServer();
    const { user } = open("#/pipeline");
    await user.click(await screen.findByRole("button", { name: m.pipeline.add }));
    await user.type(screen.getByLabelText(m.application.company), "Acme");
    await user.type(screen.getByLabelText(m.application.role), "Nurse");
    const day = screen.getByLabelText(m.application.appliedOn);
    fireEvent.change(day, { target: { value: "0027-01-05" } });
    const panel = within(screen.getByRole("dialog"));
    await user.click(panel.getByRole("button", { name: m.application.create }));
    expect(day).toHaveAccessibleDescription(m.dates.year);
    expect(changes(server)).toEqual([]);
  });

  it("gives the focus back to the card when it closes", async () => {
    useServer();
    const { user } = open("#/pipeline");
    const card = await screen.findByRole("button", { name: "Learning designer" });
    await user.click(card);
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(card).toHaveFocus();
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

  it("does not delete what changed in another window before it is seen", async () => {
    const server = useServer();
    const { user } = open("#/pipeline");
    await user.click(await screen.findByRole("button", { name: "Electrician" }));
    changeElsewhere(server, 4, { notes: "Their notes" });
    await user.click(screen.getByRole("button", { name: m.application.delete }));
    const question = within(screen.getByRole("alertdialog", { name: m.application.deleteTitle }));
    await user.click(question.getByRole("button", { name: m.application.deleteConfirm }));
    // What changed is shown, and nothing can be deleted before the newer version was chosen.
    const note = await screen.findByRole("alert");
    expect(note).toHaveTextContent(m.conflict.now(m.application.notes, "Their notes"));
    expect(stored(server, 4)?.notes).toBe("Their notes");
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(screen.getByRole("button", { name: m.application.delete })).toBeDisabled();

    await user.click(screen.getByRole("button", { name: m.conflict.useNewer }));
    expect(screen.getByLabelText(/^Notes/)).toHaveValue("Their notes");
    await user.click(screen.getByRole("button", { name: m.application.delete }));
    await user.click(screen.getByRole("button", { name: m.application.deleteConfirm }));
    await waitFor(() => expect(stored(server, 4)).toBeUndefined());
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

it("takes back the date when a card goes to Applied and back to Saved", async () => {
  const server = useServer();
  const saved = server.state.applications.find((each) => each.stage === "saved");
  if (!saved) throw new Error("nothing is saved");
  const label = m.pipeline.moveLabel(saved.role, saved.company);
  const { user } = open("#/pipeline");
  (await screen.findByRole("button", { name: label })).focus();
  await user.keyboard("{Enter}{ArrowDown}{Enter}");
  await screen.findByText(m.pipeline.moved(saved.company, m.stages.applied));
  expect(stored(server, saved.id)?.applied_on).not.toBeNull();
  await waitFor(() => expect(screen.getByRole("button", { name: label })).toHaveFocus());
  await user.keyboard("{Enter}{Home}{Enter}");
  await screen.findByText(m.pipeline.moved(saved.company, m.stages.saved));
  expect(stored(server, saved.id)).toMatchObject({ stage: "saved", applied_on: null });
});

it("says when a search only fits finished applications", async () => {
  useServer();
  const { user } = open("#/pipeline?finished=true");
  await screen.findByRole("button", { name: "Electrician" });
  const finished = document.querySelector<HTMLElement>('[data-stage="rejected"] li button');
  const role = finished?.textContent ?? "";
  expect(role).not.toBe("");
  await user.click(screen.getByRole("checkbox", { name: m.pipeline.showClosed }));
  await user.type(screen.getByRole("searchbox", { name: m.pipeline.search }), role);
  expect(await screen.findByText(/finished applications? match/)).toBeVisible();
  expect(screen.queryByText(m.pipeline.noMatchTitle)).toBeNull();
  await user.click(screen.getByRole("button", { name: m.pipeline.showClosed }));
  expect(await screen.findByRole("button", { name: role })).toBeVisible();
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

it("explains a table with nothing in it when every application is finished", async () => {
  const server = useServer();
  server.state.applications = server.state.applications.map((each) => ({
    ...each,
    stage: "rejected",
  }));
  const { user } = open("#/pipeline?view=table");
  const all = server.state.applications.length;
  expect(await screen.findByText(m.pipeline.allClosedTitle(all))).toBeVisible();
  expect(screen.queryByRole("table")).toBeNull();
  // The box to show them has the same name, so this is the button.
  await user.click(screen.getByRole("button", { name: m.pipeline.showClosed }));
  expect(screen.getAllByRole("rowheader")).toHaveLength(all);
});
