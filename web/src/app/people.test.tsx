import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { addDays, formatDate, today } from "../lib/format.ts";
import { m } from "../messages.ts";
import { changes, open, useServer } from "../test/render.tsx";

const pages = () =>
  within(screen.getAllByRole("navigation", { name: m.app.mainNav })[0] as HTMLElement);

describe("people", () => {
  it("is not in the menu until there is someone", async () => {
    const server = useServer();
    server.state.people = [];
    open("#/insights");
    await screen.findByText(m.insights.funnelTitle);
    expect(pages().queryByText(m.pages.people)).toBeNull();
  });

  it("shows who works there, and remembers when they were asked", async () => {
    const server = useServer();
    const job = server.state.jobs.find(
      (each) => each.company === "Copperline Electric" && !each.application_id,
    );
    if (!job) throw new Error("no job");
    const { user } = open(`#/jobs?job=${job.id}`);
    const here = within(await screen.findByRole("region", { name: m.people.here }));
    expect(await here.findByText("Imani Clarke")).toBeVisible();

    // The job is not tracked yet. Asking about it puts it in the pipeline.
    await user.click(here.getByRole("button", { name: m.people.askedLabel("Imani Clarke") }));
    expect(await here.findByText(new RegExp(m.people.askedOn(formatDate(today()))))).toBeVisible();
    const added = server.state.applications.at(-1);
    expect(added).toMatchObject({ job_id: job.id, stage: "saved" });
    expect(server.state.people[0]?.links).toEqual([
      { application_id: added?.id, asked_on: today() },
    ]);
  });

  it("adds someone at an application, and links them to it", async () => {
    const server = useServer();
    const application = server.state.applications[0];
    if (!application) throw new Error("no application");
    const { user } = open("#/pipeline");
    await user.click(
      (await screen.findAllByRole("button", { name: new RegExp(application.role) }))[0] as Element,
    );
    const here = within(await screen.findByRole("region", { name: m.people.here }));
    await user.click(here.getByRole("button", { name: m.people.addHere }));
    expect(screen.getByLabelText(new RegExp(m.people.company))).toHaveValue(application.company);
    await user.type(screen.getByLabelText(m.people.name), "Ben Osei");
    const dialogs = screen.getAllByRole("dialog");
    await user.click(
      within(dialogs.at(-1) as HTMLElement).getByRole("button", { name: m.common.save }),
    );
    expect(await here.findByText("Ben Osei")).toBeVisible();
    expect(server.state.people.at(-1)?.links[0]?.application_id).toBe(application.id);
  });

  it("does not overwrite a change from another window, and keeps what was typed", async () => {
    const server = useServer();
    const { user } = open("#/people");
    await user.click(await screen.findByRole("button", { name: "Imani Clarke" }));
    const role = screen.getByLabelText(new RegExp(m.people.role));
    await user.type(role, ", north");
    const person = server.state.people[0];
    if (!person) throw new Error("no person");
    Object.assign(person, { role: "Director", updated_at: "2030-01-01T00:00:00Z" });
    await user.click(screen.getByRole("button", { name: m.common.save }));
    expect(await screen.findByText(/changed in another window/)).toBeVisible();
    expect(role).toHaveValue("Site manager, north");
    expect(person.role).toBe("Director");
    await user.click(screen.getByRole("button", { name: m.common.save }));
    await waitFor(() => expect(server.state.people[0]?.role).toBe("Site manager, north"));
  });

  it("does not remove someone who changed in another window without saying so", async () => {
    const server = useServer();
    const { user } = open("#/people");
    await user.click(await screen.findByRole("button", { name: "Imani Clarke" }));
    Object.assign(server.state.people[0] ?? {}, {
      notes: "New number",
      updated_at: "2030-01-01T00:00:00Z",
    });
    const remove = async () => {
      await user.click(screen.getByRole("button", { name: m.common.remove }));
      const question = within(screen.getByRole("alertdialog"));
      await user.click(question.getByRole("button", { name: m.common.remove }));
    };
    await remove();
    expect(await screen.findByText(/changed in another window/)).toBeVisible();
    expect(server.state.people[0]?.notes).toBe("New number");
    await remove();
    await waitFor(() => expect(server.state.people[0]?.name).not.toBe("Imani Clarke"));
  });

  it("keeps what is typed while a slow save is under way", async () => {
    const server = useServer();
    const { user } = open("#/people");
    await user.click(await screen.findByRole("button", { name: "Imani Clarke" }));
    const working = globalThis.fetch;
    let answer = () => {};
    const held = new Promise<void>((resolve) => {
      answer = resolve;
    });
    vi.stubGlobal("fetch", async (input: string, init?: RequestInit) => {
      if (init?.method === "PUT") await held;
      return working(input, init);
    });
    const notes = screen.getByLabelText(new RegExp(m.people.notes));
    await user.type(notes, "First");
    await user.click(screen.getByRole("button", { name: m.common.save }));
    await user.type(notes, ", second");
    answer();
    await screen.findByText(m.people.saved("Imani Clarke"));
    expect(server.state.people[0]?.notes).toBe("First");
    expect(notes).toHaveValue("First, second");
    await user.click(screen.getByRole("button", { name: m.common.save }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(server.state.people[0]?.notes).toBe("First, second");
  });

  it("does not add someone twice when linking them fails", async () => {
    const server = useServer();
    const { user } = open("#/pipeline");
    await user.click(await screen.findByRole("button", { name: "Learning designer" }));
    await user.click(await screen.findByRole("button", { name: m.people.addHere }));
    const before = server.state.people.length;
    await user.type(screen.getByLabelText(m.people.name), "Ana Example");
    const application = server.state.applications.find((each) => each.role === "Learning designer");
    server.failNext(`/applications/${application?.id}/people/1000`, 500, { error: "Not linked." });
    const save = screen.getAllByRole("button", { name: m.common.save }).at(-1);
    if (save) await user.click(save);
    expect(await screen.findByText("Not linked.")).toBeVisible();
    await waitFor(() => expect(screen.queryByLabelText(m.people.name)).toBeNull());
    expect(server.state.people).toHaveLength(before + 1);
  });

  it("reminds once on Today", async () => {
    const server = useServer();
    const person = server.state.people[0];
    const application = server.state.applications.find((each) => each.stage === "applied");
    if (!person || !application) throw new Error("nobody to ask");
    person.links = [{ application_id: application.id, asked_on: addDays(today(), -8) }];
    const { user } = open("#/today");
    await user.click(
      await screen.findByRole("button", { name: m.today.referralDoneLabel(person.name) }),
    );
    await waitFor(() => expect(screen.queryByText(m.today.referralTitle)).toBeNull());
    expect(changes(server).at(-1)?.path).toBe(
      `/applications/${application.id}/people/${person.id}/followed-up`,
    );
  });
});
