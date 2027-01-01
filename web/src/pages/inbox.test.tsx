import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { m } from "../messages.ts";
import { changes, open, useServer } from "../test/render.tsx";

const card = async (subject: string) =>
  within(await screen.findByRole("listitem", { name: subject }));
const INTERVIEW = "Your application: can you come in next week?";
const REJECTION = "An update on your application";
const RECEIVED = "We have your application";
const UNKNOWN = "Next step: short online exercise";

describe("email suggestions", () => {
  it("change nothing until the user approves", async () => {
    const server = useServer();
    const { user } = open("#/inbox");
    const email = await card(INTERVIEW);
    expect(screen.getByText(m.inbox.promise)).toBeVisible();
    expect(email.getByText("Move Copperline Electric from Applied to Interview")).toBeVisible();
    expect(changes(server)).toEqual([]);

    await user.click(email.getByRole("button", { name: /^Approve/ }));
    await waitFor(() => expect(screen.queryByText(INTERVIEW)).toBeNull());
    expect(changes(server)).toHaveLength(1);
    expect(changes(server)[0]).toMatchObject({
      path: "/suggestions/1",
      body: { action: "approve", application_id: 4, stage: "interview" },
    });
    expect(server.state.history.get(4)?.at(-1)).toMatchObject({ to: "interview", by_email: true });
  });

  it("can be changed first, but never backwards", async () => {
    const server = useServer();
    const { user } = open("#/inbox");
    const email = await card(INTERVIEW);
    await user.click(email.getByRole("button", { name: m.inbox.changeLabel(INTERVIEW) }));
    await user.selectOptions(email.getByLabelText(m.inbox.applicationField), "1");
    const stage = email.getByLabelText(m.inbox.stageField);
    expect(
      within(stage)
        .getAllByRole("option")
        .map((each) => each.textContent),
    ).toEqual([
      m.inbox.keepAt(m.stages.assessment),
      m.stages.interview,
      m.stages.offer,
      m.stages.accepted,
      m.stages.rejected,
      m.stages.withdrawn,
    ]);
    await user.selectOptions(stage, "offer");
    await user.click(email.getByRole("button", { name: m.inbox.applyChange }));
    await waitFor(() => expect(screen.queryByText(INTERVIEW)).toBeNull());
    expect(changes(server)[0]?.body).toEqual({
      action: "approve",
      application_id: 1,
      stage: "offer",
    });
  });

  it("need an application before they can be approved", async () => {
    const server = useServer();
    const { user } = open("#/inbox");
    const email = await card(UNKNOWN);
    expect(email.queryByRole("button", { name: /^Approve/ })).toBeNull();
    await user.click(email.getByRole("button", { name: m.inbox.chooseLabel(UNKNOWN) }));
    await user.click(email.getByRole("button", { name: m.inbox.applyChange }));
    expect(email.getByText(m.inbox.applicationRequired)).toBeVisible();
    expect(changes(server)).toEqual([]);
  });

  it("are dismissed only after a question", async () => {
    const server = useServer();
    const { user } = open("#/inbox");
    const email = await card(REJECTION);
    await user.click(email.getByRole("button", { name: m.inbox.dismissLabel(REJECTION) }));
    expect(changes(server)).toEqual([]);
    await user.click(email.getByRole("button", { name: m.inbox.dismissYes }));
    await waitFor(() => expect(screen.queryByText(REJECTION)).toBeNull());
    expect(changes(server)[0]?.body).toEqual({ action: "dismiss" });
    expect(server.state.applications.find((each) => each.id === 5)?.stage).toBe("applied");
  });

  it("need no question when they propose no change", async () => {
    const server = useServer();
    const { user } = open("#/inbox");
    const email = await card(RECEIVED);
    await user.click(email.getByRole("button", { name: m.inbox.gotItLabel(RECEIVED) }));
    await waitFor(() => expect(screen.queryByText(RECEIVED)).toBeNull());
    expect(changes(server)[0]?.body).toEqual({ action: "dismiss" });
  });

  it("show a refusal and then how things are now", async () => {
    const server = useServer();
    const { user } = open("#/inbox");
    const email = await card(INTERVIEW);
    // The same application moved on in another window.
    server.state.applications = server.state.applications.map((each) =>
      each.id === 4 ? { ...each, stage: "offer" } : each,
    );
    await user.click(email.getByRole("button", { name: /^Approve/ }));
    expect(await email.findByRole("alert")).toHaveTextContent("would move the application back");
    expect(
      await email.findByText(m.inbox.suggestNone("Copperline Electric", m.stages.offer)),
    ).toBeVisible();
  });

  it("explain how to start when no email is connected", async () => {
    useServer("empty");
    open("#/inbox");
    expect(await screen.findByText(m.inbox.noAccountTitle)).toBeVisible();
    expect(screen.getByRole("link", { name: m.inbox.connect })).toHaveAttribute(
      "href",
      "#/settings?section=mail",
    );
  });
});
