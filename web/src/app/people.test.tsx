import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { invalidate } from "../api/store.ts";
import { addDays, formatDate, today } from "../lib/format.ts";
import { forget, keep, keptValue } from "../lib/kept.ts";
import { m } from "../messages.ts";
import { changes, halfFill, open, useServer } from "../test/render.tsx";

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

  it("keeps the search while it has a word in it, however few people are left", async () => {
    const server = useServer();
    const [someone] = server.state.people;
    if (!someone) throw new Error("nobody");
    server.state.people = Array.from({ length: 9 }, (_, index) => ({
      ...someone,
      id: index + 1,
      name: `Person ${index + 1}`,
    }));
    const { user } = open("#/people");
    await user.type(await screen.findByLabelText(m.people.search), "Person 9");
    expect(screen.queryByText("Person 1")).toBeNull();
    server.state.people = server.state.people.slice(0, 8);
    await invalidate("people");
    expect(await screen.findByText(m.people.noMatch)).toBeVisible();
    await user.clear(screen.getByLabelText(m.people.search));
    expect(await screen.findByText("Person 1")).toBeVisible();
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
      { application_id: added?.id, asked_on: today(), reminder_on: addDays(today(), 7) },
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

  it("links someone with a button, and can take that back", async () => {
    const server = useServer();
    const application = server.state.applications[0];
    const person = server.state.people[0];
    if (!application || !person) throw new Error("nothing to link");
    person.company = "Somewhere Else";
    person.links = [];
    const isLinked = () =>
      server.state.people[0]?.links.some((link) => link.application_id === application.id);
    const { user } = open("#/pipeline");
    await user.click(
      (await screen.findAllByRole("button", { name: new RegExp(application.role) }))[0] as Element,
    );
    const here = within(await screen.findByRole("region", { name: m.people.here }));
    await user.selectOptions(await here.findByLabelText(m.people.linkOther), String(person.id));
    expect(isLinked()).toBe(false);
    await user.click(here.getByRole("button", { name: m.people.link }));
    const unlink = { name: m.people.unlinkLabel(person.name) };
    await user.click(await here.findByRole("button", unlink));
    await waitFor(() => expect(isLinked()).toBe(false));
    await waitFor(() => expect(here.queryByRole("button", unlink)).toBeNull());
    await user.click(await screen.findByRole("button", { name: m.common.undo }));
    expect(await here.findByRole("button", unlink)).toBeVisible();
    expect(isLinked()).toBe(true);
  });

  it("shows messages inside the panel in front, where they can be reached", async () => {
    const server = useServer();
    const application = server.state.applications[0];
    const person = server.state.people[0];
    if (!application || !person) throw new Error("nothing to link");
    const asked_on = addDays(today(), -8);
    person.company = application.company;
    person.links = [{ application_id: application.id, asked_on, reminder_on: null }];
    server.state.reminded.add(`${application.id}-${person.id}`);
    const { user } = open("#/pipeline");
    await user.click(
      (await screen.findAllByRole("button", { name: new RegExp(application.role) }))[0] as Element,
    );
    const panel = within(await screen.findByRole("dialog"));
    await user.click(await panel.findByRole("button", { name: m.people.unlinkLabel(person.name) }));
    await user.click(await panel.findByRole("button", { name: m.common.undo }));
    // The day is back, and a reminder that was done with is not.
    await waitFor(() => expect(server.state.people[0]?.links[0]?.asked_on).toBe(asked_on));
    await waitFor(() => expect(server.state.people[0]?.links[0]?.reminder_on).toBeNull());
  });

  it("keeps a person typed for one employer when another with a longer name is closed", async () => {
    keep("person new at Acme Health", { base: null, draft: {} });
    forget("person new at Acme");
    expect(keptValue("person new at Acme Health")).toBeDefined();
  });

  describe("when a person changed in another window", () => {
    const conflict = async () => {
      const server = useServer();
      const { user } = open("#/people");
      await user.click(await screen.findByRole("button", { name: "Imani Clarke" }));
      await user.type(screen.getByLabelText(new RegExp(m.people.role)), ", north");
      const person = server.state.people[0];
      if (!person) throw new Error("no person");
      const theirs = { role: "Director", notes: "Call after six" };
      Object.assign(person, theirs, { updated_at: "2030-01-01T00:00:00Z" });
      await user.click(screen.getByRole("button", { name: m.common.save }));
      const note = await screen.findByRole("alert");
      expect(note).toHaveTextContent(m.conflict.now(m.people.role, "Director"));
      expect(note).toHaveTextContent(m.conflict.now(m.people.notes, "Call after six"));
      expect(note).toHaveTextContent(m.conflict.both);
      // Nothing can be saved or removed before the choice is made.
      expect(screen.getByRole("button", { name: m.common.save })).toBeDisabled();
      expect(screen.getByRole("button", { name: m.common.remove })).toBeDisabled();
      expect(screen.getByLabelText(new RegExp(m.people.role))).toHaveValue("Site manager, north");
      expect(server.state.people[0]).toMatchObject(theirs);
      return { server, user };
    };

    it("keeps what was typed, and what changed in other fields", async () => {
      const { server, user } = await conflict();
      await user.click(screen.getByRole("button", { name: m.conflict.keepMine }));
      await user.click(screen.getByRole("button", { name: m.common.save }));
      await screen.findByText(m.people.saved("Imani Clarke"));
      expect(server.state.people[0]).toMatchObject({
        role: "Site manager, north",
        notes: "Call after six",
      });
    });

    it("can show the newer version instead", async () => {
      const { server, user } = await conflict();
      await user.click(screen.getByRole("button", { name: m.conflict.useNewer }));
      expect(screen.getByLabelText(new RegExp(m.people.role))).toHaveValue("Director");
      expect(screen.getByLabelText(new RegExp(m.people.notes))).toHaveValue("Call after six");
      expect(server.state.people[0]?.role).toBe("Director");
    });
  });

  it("shows that people did not load, and not that there is nobody", async () => {
    const server = useServer();
    server.failNext("/people", 500, { error: "Could not read the people." });
    const { user } = open("#/jobs?job=5");
    const here = within(await screen.findByRole("region", { name: m.people.here }));
    expect(await here.findByRole("alert")).toHaveTextContent("Could not read the people.");
    expect(here.queryByText(m.people.hereHint)).toBeNull();
    await user.click(here.getByRole("button", { name: m.common.retry }));
    expect(await here.findByText(m.people.hereHint)).toBeVisible();
  });

  it("is in the menu when it did not load, so that the reason can be found", async () => {
    const server = useServer();
    server.failNext("/people", 500, { error: "Could not read the people." });
    open("#/insights");
    await screen.findByText(m.insights.funnelTitle);
    expect(pages().getByText(m.pages.people)).toBeInTheDocument();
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
    const note = await screen.findByRole("alert");
    expect(note).toHaveTextContent(m.conflict.now(m.people.notes, "New number"));
    expect(server.state.people[0]?.notes).toBe("New number");
    expect(screen.getByRole("button", { name: m.common.remove })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: m.conflict.useNewer }));
    expect(screen.getByLabelText(new RegExp(m.people.notes))).toHaveValue("New number");
    await remove();
    await waitFor(() => expect(server.state.people[0]?.name).not.toBe("Imani Clarke"));
  });

  it("promises a reminder only when one will come, and names its day", async () => {
    const server = useServer();
    const ask = async (role: string) => {
      const { user, unmount } = open("#/pipeline");
      await user.click(await screen.findByRole("button", { name: role }));
      const person = server.state.people[0];
      if (person) person.company = screen.getByLabelText<HTMLInputElement>(/^Company/).value;
      await user.keyboard("{Escape}");
      await invalidate("people");
      await user.click(screen.getByRole("button", { name: role }));
      const label = m.people.askedLabel("Imani Clarke");
      await user.click(await screen.findByRole("button", { name: label }));
      return unmount;
    };
    const unmount = await ask("Electrician");
    const day = formatDate(addDays(today(), 7));
    expect(await screen.findByText(m.people.askedToast("Imani Clarke", day))).toBeVisible();
    unmount();
    // An interview is under way, so nobody needs a reminder about a referral.
    await ask("Ward nurse, surgery");
    expect(await screen.findByText(m.people.askedNoReminder("Imani Clarke"))).toBeVisible();
    expect(screen.queryByText(/remind you/)).toBeNull();
  });

  it("does not change the day someone was asked to one that is half filled in", async () => {
    const server = useServer();
    const person = server.state.people[0];
    const application = server.state.applications.find((each) => each.role === "Electrician");
    if (!person || !application) throw new Error("nobody to ask");
    person.links = [
      { application_id: application.id, asked_on: addDays(today(), -3), reminder_on: null },
    ];
    const { user } = open("#/pipeline");
    await user.click(await screen.findByRole("button", { name: "Electrician" }));
    await user.click(await screen.findByRole("button", { name: m.people.changeDate }));
    const day = screen.getByLabelText(m.people.askedDate);
    const save = () => user.click(screen.getByRole("button", { name: m.common.save }));
    halfFill(day);
    await save();
    expect(day).toHaveAccessibleDescription(m.dates.unclear);
    halfFill(day, false);
    fireEvent.change(day, { target: { value: addDays(today(), 2) } });
    await save();
    expect(day).toHaveAccessibleDescription(m.dates.future);
    expect(changes(server)).toEqual([]);
    expect(person.links[0]?.asked_on).toBe(addDays(today(), -3));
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
    person.links = [
      { application_id: application.id, asked_on: addDays(today(), -8), reminder_on: null },
    ];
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
