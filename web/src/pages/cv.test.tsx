import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { m } from "../messages.ts";
import { changes, open, useServer } from "../test/render.tsx";

const words = (title: string) =>
  within(screen.getByRole("list", { name: title }))
    .getAllByRole("listitem")
    .map((each) => each.textContent);

const connectAi = (server: ReturnType<typeof useServer>) => {
  server.ai = {
    connected: true,
    provider: "anthropic",
    model: "claude-opus-5-6",
    base_url: null,
    has_key: true,
  };
};

describe("the CV check", () => {
  it("shows the score, how it adds up, and what to do about each finding", async () => {
    useServer();
    open("#/cv");
    const score = within(await screen.findByRole("region", { name: m.cv.scoreTitle }));
    expect(score.getByText(m.cv.scoreOf(80))).toBeInTheDocument();
    expect(score.getByText("24 of 25")).toBeVisible();
    expect(score.getByText(m.cv.scoreGuide)).toBeVisible();
    const urgent = within(screen.getByRole("region", { name: m.severities.high }));
    expect(urgent.getByText(/Start each line with an action/)).toBeVisible();
    expect(screen.queryByText(m.cv.matched)).toBeNull();
  });

  it("compares the CV with pasted text", async () => {
    const server = useServer();
    const { user } = open("#/cv");
    await user.selectOptions(await screen.findByLabelText(m.cv.matchSource), m.cv.matchPaste);
    await user.type(screen.getByLabelText(m.cv.pasteLabel), "We need SQL and Figma");
    await user.click(screen.getByRole("button", { name: m.cv.compare }));
    await screen.findByRole("list", { name: m.cv.matched });
    expect(words(m.cv.matched)).toEqual(["SQL"]);
    expect(words(m.cv.missing)).toEqual(["Figma"]);
    expect(changes(server).at(-1)?.body).toEqual({ job_description: "We need SQL and Figma" });
  });

  it("compares the CV with the job the user came from", async () => {
    const server = useServer();
    open("#/cv?job=19&name=Senior%20data%20analyst%20at%20Tallgrass%20Insights");
    await screen.findByRole("list", { name: m.cv.missing });
    expect(words(m.cv.missing)).toContain("Python");
    expect(screen.getByLabelText(m.cv.matchSource)).toHaveDisplayValue(
      "Senior data analyst at Tallgrass Insights",
    );
    expect(changes(server)[0]?.body).toEqual({ job_id: 19 });
  });

  it("starts with an upload, and refuses a file it cannot read", async () => {
    const server = useServer("empty");
    open("#/cv");
    // A dropped file does not pass through the filter of the file picker.
    const user = userEvent.setup({ applyAccept: false });
    const input = await screen.findByLabelText(m.cv.choose, { selector: "input" });
    const picture = new File(["x"], "me.png", { type: "image/png" });
    await user.upload(input, picture);
    expect(await screen.findByRole("alert")).toHaveTextContent(m.cv.wrongType);
    expect(changes(server)).toEqual([]);

    await user.upload(input, new File(["SQL and writing"], "me.txt"));
    expect(await screen.findByText("me.txt")).toBeVisible();
    expect(await screen.findByRole("region", { name: m.cv.scoreTitle })).toBeVisible();
  });
});

describe("AI help", () => {
  it("is optional and says so when it is off", async () => {
    useServer();
    open("#/cv?job=2");
    expect(await screen.findByText(m.cv.aiOffBody)).toBeVisible();
    expect(screen.queryByRole("button", { name: m.cv.improveButton })).toBeNull();
  });

  it("sends nothing until asked, then shows edits side by side with facts to check", async () => {
    const server = useServer();
    connectAi(server);
    const { user } = open("#/cv?job=2");
    const button = await screen.findByRole("button", { name: m.cv.improveButton });
    expect(server.requests.some(({ path }) => path.startsWith("/ai/"))).toBe(false);
    expect(screen.getByText(m.cv.aiPrivacy("Anthropic"))).toBeVisible();

    await user.click(button);
    const first = (await screen.findByText(m.cv.editTitle(1, 3))).closest("li");
    if (!first) throw new Error("no suggestion");
    expect(within(first).getByText("Responsible for weekly reports to managers")).toBeVisible();
    expect(within(first).getByText(m.cv.checkFacts)).toBeVisible();
    expect([...first.querySelectorAll("mark")].map((each) => each.textContent)).toEqual([
      "4 managers",
      "costs",
    ]);
    const second = screen.getByText(m.cv.editTitle(2, 3)).closest("li");
    expect(second?.querySelector("mark")).toBeNull();
  });

  it("needs a question before it drafts an answer", async () => {
    const server = useServer();
    connectAi(server);
    const { user } = open("#/cv?job=2");
    await user.click(await screen.findByRole("radio", { name: m.cv.aiTabs.question }));
    await user.click(screen.getByRole("button", { name: m.cv.questionButton }));
    expect(screen.getByText(m.cv.questionRequired)).toBeVisible();
    await user.type(screen.getByLabelText(m.cv.question), "Why us?");
    await user.click(screen.getByRole("button", { name: m.cv.questionButton }));
    expect(await screen.findByText(m.cv.draftHint)).toBeVisible();
    await waitFor(() =>
      expect(changes(server).at(-1)).toMatchObject({
        path: "/ai/answer",
        body: { job_id: 2, question: "Why us?" },
      }),
    );
  });
});
