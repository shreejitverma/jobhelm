import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { invalidate } from "../api/store.ts";
import { Advice } from "../app/ai-help.tsx";
import { hasUnsaved } from "../lib/kept.ts";
import { m } from "../messages.ts";
import { changes, holdBack, open, useServer } from "../test/render.tsx";

const words = (title: string) =>
  within(screen.getByRole("list", { name: title }))
    .getAllByRole("listitem")
    .map((each) => (each.querySelector("span") ?? each).textContent);

const connectAi = (server: ReturnType<typeof useServer>) => {
  server.ai = {
    provider: "anthropic",
    model: "claude-opus-5-6",
    base_url: null,
    has_key: true,
  };
};

describe("the CV page", () => {
  it("still names the job it compares with when that leaves the pipeline", async () => {
    const server = useServer();
    const job = server.state.applications.find(
      (each) => each.job_id !== null && each.stage === "applied",
    );
    if (!job) throw new Error("no application");
    const name = m.common.at(job.role, job.company);
    const { user } = open("#/cv");
    const source = await screen.findByLabelText(m.cv.matchSource);
    await waitFor(() => expect(within(source).getByText(name)).toBeInTheDocument());
    await user.selectOptions(source, name);
    job.stage = "rejected";
    window.location.hash = "#/insights";
    await screen.findByText(m.insights.funnelTitle);
    await act(() => invalidate("applications"));
    window.location.hash = "#/cv";
    const again = await screen.findByLabelText(m.cv.matchSource);
    await waitFor(() => expect(again).toHaveDisplayValue(name));
    await user.selectOptions(again, m.cv.matchNone);
    expect(again).toHaveDisplayValue(m.cv.matchNone);
    expect(screen.queryByText(m.cv.matched)).toBeNull();
  });

  it("keeps the text open when a letter is typed and taken back", async () => {
    useServer();
    const { user } = open("#/cv");
    await user.click(await screen.findByRole("button", { name: m.cv.changeText }));
    const field = await screen.findByLabelText(m.cv.pasteCvLabel);
    await user.type(field, "x");
    await user.type(field, "{Backspace}");
    expect(screen.getByLabelText(m.cv.pasteCvLabel)).toBeVisible();
  });

  it("takes no more words while a text is being saved", async () => {
    useServer();
    const { user } = open("#/cv");
    await user.click(await screen.findByRole("button", { name: m.cv.changeText }));
    const field = await screen.findByLabelText(m.cv.pasteCvLabel);
    await user.type(field, " more");
    const release = holdBack((_, method) => method === "PUT");
    await user.click(screen.getByRole("button", { name: m.cv.saveText }));
    expect(field).toBeDisabled();
    release();
    await waitFor(() => expect(screen.queryByLabelText(m.cv.pasteCvLabel)).toBeNull());

    await user.click(screen.getByRole("button", { name: m.cv.rename }));
    const name = screen.getByLabelText(m.cv.name);
    await user.type(name, " 2");
    const named = holdBack((_, method) => method === "PUT");
    await user.click(screen.getByRole("button", { name: m.common.save }));
    expect(name).toBeDisabled();
    named();
    await waitFor(() => expect(screen.queryByLabelText(m.cv.name)).toBeNull());
  });

  it("removes a CV once, however often the button is pressed", async () => {
    const server = useServer();
    const { user } = open("#/cv");
    await user.click(await screen.findByRole("button", { name: m.common.remove }));
    const question = within(await screen.findByRole("alertdialog"));
    const release = holdBack((_, method) => method === "DELETE");
    const confirm = question.getByRole("button", { name: m.common.remove });
    await user.click(confirm);
    await user.click(confirm);
    release();
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(changes(server).filter((each) => each.method === "DELETE")).toHaveLength(1);
  });
});

describe("the CV check", () => {
  it("shows the score, how it adds up, and what to do about each finding", async () => {
    useServer();
    open("#/cv");
    const score = within(await screen.findByRole("region", { name: m.cv.scoreTitle }));
    expect(score.getByText(m.cv.scoreOf(87))).toBeInTheDocument();
    expect(score.getByText("22 of 35")).toBeVisible();
    expect(score.getByText(/JobHelm's own guide/)).toBeVisible();
    const urgent = within(screen.getByRole("region", { name: m.severities.high }));
    expect(urgent.getByText(/Correct it, or say t/)).toBeVisible();
    expect(urgent.getByText(m.cv.cost(8))).toBeVisible();
    const places = within(urgent.getByRole("list", { name: m.cv.places }));
    expect(places.getAllByRole("listitem")).toHaveLength(2);
    expect(places.getByText(m.cv.place(23, "EDUCATION"))).toBeVisible();
    const toKnow = within(screen.getByRole("region", { name: m.severities.info }));
    expect(toKnow.queryByText(m.cv.cost(0))).toBeNull();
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
    const found = screen.getByRole("list", { name: m.cv.matched });
    expect(within(found).getByText(/SQL, spreadsheets, and dashboards/)).toBeVisible();
    expect(screen.getByText(m.cv.missingHint)).toBeVisible();
    expect(words(m.cv.missing)).toEqual(["Figma"]);
    expect(changes(server).at(-1)?.body).toEqual({
      cv_id: 1,
      job_description: "We need SQL and Figma",
    });
  });

  it("says when it found nothing to compare", async () => {
    useServer();
    const { user } = open("#/cv");
    await user.selectOptions(await screen.findByLabelText(m.cv.matchSource), m.cv.matchPaste);
    await user.type(screen.getByLabelText(m.cv.pasteLabel), "Come and join us");
    await user.click(screen.getByRole("button", { name: m.cv.compare }));
    expect(await screen.findByText(m.cv.noKeywords)).toBeVisible();
    expect(screen.queryByText(m.cv.noMissing)).toBeNull();
  });

  it("asks about what it is not sure of, and never claims the list is complete", async () => {
    const server = useServer();
    const [cv] = server.state.cvs;
    if (cv) cv.text = "Robin Ashdown. Trade licence.";
    const { user } = open("#/cv");
    await user.selectOptions(await screen.findByLabelText(m.cv.matchSource), m.cv.matchPaste);
    const compare = async (text: string) => {
      const box = screen.getByLabelText(m.cv.pasteLabel);
      await user.clear(box);
      await user.type(box, text);
      await user.click(screen.getByRole("button", { name: m.cv.compare }));
    };
    await compare("You like planning");
    await screen.findByRole("list", { name: m.cv.possible });
    expect(words(m.cv.possible)).toEqual(["planning"]);
    expect(screen.queryByRole("list", { name: m.cv.missing })).toBeNull();
    expect(screen.queryByText(/% of the words it is sure about/)).toBeNull();
    expect(screen.getByText(m.cv.aStart)).toBeVisible();

    await compare("You have a driving licence");
    expect(await screen.findByText(m.cv.general("licence", "driving licence"))).toBeVisible();
    expect(screen.getByText(m.cv.coverage(0))).toBeVisible();
  });

  it("compares the CV with the job the user came from", async () => {
    const server = useServer();
    open("#/cv?job=19&name=Senior%20data%20analyst%20at%20Tallgrass%20Insights");
    await screen.findByRole("list", { name: m.cv.missing });
    expect(words(m.cv.matched)).toContain(`SQL ${m.cv.required}`);
    expect(words(m.cv.missing)).toContain("Python");
    expect(screen.getByText(/If one does not apply to you, leave it out/)).toBeVisible();
    expect(screen.getByText(/found \d+% of the words it is sure about/)).toBeVisible();
    expect(screen.getByLabelText(m.cv.matchSource)).toHaveDisplayValue(
      "Senior data analyst at Tallgrass Insights",
    );
    expect(changes(server)[0]?.body).toEqual({ cv_id: 1, job_id: 19 });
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

describe("a CV without a file", () => {
  it("can be pasted", async () => {
    const server = useServer("empty");
    const { user } = open("#/cv");
    await user.click(await screen.findByText(m.cv.pasteInstead));
    await user.type(screen.getByLabelText(m.cv.pasteCvLabel), "Robin, SQL");
    await user.click(screen.getByRole("button", { name: m.cv.pasteCvButton }));
    expect(await screen.findByRole("region", { name: m.cv.scoreTitle })).toBeVisible();
    expect(changes(server)[0]).toMatchObject({ path: "/cvs", body: { text: "Robin, SQL" } });
  });
});

describe("the text of a CV", () => {
  it("can be corrected after it was pasted", async () => {
    const server = useServer();
    const before = server.state.cvs[0]?.text ?? "";
    const { user } = open("#/cv");
    await user.click(await screen.findByRole("button", { name: m.cv.changeText }));
    const text = await screen.findByLabelText(m.cv.pasteCvLabel);
    expect(text).toHaveValue(before);
    await user.type(text, "More");
    await user.click(screen.getByRole("button", { name: m.cv.saveText }));
    await waitFor(() => expect(screen.queryByLabelText(m.cv.pasteCvLabel)).toBeNull());
    expect(server.state.cvs).toHaveLength(1);
    expect(server.state.cvs[0]?.text).toBe(`${before}More`);
  });

  it("does not replace a version from another window unseen", async () => {
    const server = useServer();
    const { user } = open("#/cv");
    await user.click(await screen.findByRole("button", { name: m.cv.changeText }));
    const text = await screen.findByLabelText(m.cv.pasteCvLabel);
    await user.clear(text);
    await user.type(text, "Mine");
    Object.assign(server.state.cvs[0] ?? {}, {
      text: "Theirs",
      updated_at: "2030-01-01T00:00:00Z",
    });
    const save = screen.getByRole("button", { name: m.cv.saveText });
    await user.click(save);
    expect(await screen.findByRole("alert")).toHaveTextContent("Theirs");
    expect(save).toBeDisabled();
    expect(server.state.cvs[0]?.text).toBe("Theirs");
    await user.click(screen.getByRole("button", { name: m.conflict.keepMine }));
    await user.click(save);
    await waitFor(() => expect(server.state.cvs[0]?.text).toBe("Mine"));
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
      "4",
      "costs",
    ]);
    expect(within(first).getByText(/"costs" is not in your CV/)).toBeVisible();
    const second = screen.getByText(m.cv.editTitle(2, 3)).closest("li");
    expect(second?.querySelector("mark")).toBeNull();
    expect(screen.getByText(m.cv.leftOut(1))).toBeVisible();
  });

  it("marks what a letter claims and the CV does not", async () => {
    const server = useServer();
    connectAi(server);
    const { user } = open("#/cv?job=2");
    await user.click(await screen.findByRole("radio", { name: m.cv.aiTabs.letter }));
    await user.click(screen.getByRole("button", { name: m.cv.letterButton }));
    expect(await screen.findByText(/"ten" is not in your CV/)).toBeVisible();
    // Only the whole word, and not the end of "written".
    const marks = [...document.querySelectorAll("mark")];
    expect(marks.map((each) => each.textContent)).toEqual(["ten"]);
  });

  it("never writes for a job that is no longer the chosen one", async () => {
    const server = useServer();
    connectAi(server);
    const { user } = open("#/cv?job=2");
    await user.click(await screen.findByRole("radio", { name: m.cv.aiTabs.letter }));
    await user.selectOptions(screen.getByLabelText(m.cv.matchSource), m.cv.matchPaste);
    expect(screen.queryByRole("button", { name: m.cv.letterButton })).toBeNull();
    expect(screen.getByText(m.cv.aiNeedJob)).toBeVisible();

    const text = screen.getByLabelText(m.cv.pasteLabel);
    await user.type(text, "We need SQL");
    await user.click(screen.getByRole("button", { name: m.cv.compare }));
    await user.click(await screen.findByRole("button", { name: m.cv.letterButton }));
    expect(await screen.findByText(m.cv.draftHint)).toBeVisible();
    expect(changes(server).at(-1)?.body).toMatchObject({ job_description: "We need SQL" });

    await user.type(text, "!");
    expect(screen.queryByRole("button", { name: m.cv.letterButton })).toBeNull();
    await waitFor(() => expect(screen.queryByText(m.cv.matched)).toBeNull());
    // The draft is not lost: it belongs to the text as it was.
    await user.type(text, "{Backspace}");
    expect(screen.getByText(m.cv.draftHint)).toBeVisible();
  });

  it("keeps questions and drafts when the tab changes or a second try fails", async () => {
    const server = useServer();
    connectAi(server);
    const { user } = open("#/cv?job=2");
    await user.click(await screen.findByRole("radio", { name: m.cv.aiTabs.question }));
    await user.type(screen.getByLabelText(m.cv.question), "Why us?");
    await user.click(screen.getByRole("button", { name: m.cv.questionButton }));
    expect(await screen.findByText(m.cv.draftHint)).toBeVisible();
    await user.click(screen.getByRole("radio", { name: m.cv.aiTabs.improve }));
    expect(screen.getByText(m.cv.draftHint)).not.toBeVisible();
    await user.click(screen.getByRole("radio", { name: m.cv.aiTabs.question }));
    expect(screen.getByLabelText(m.cv.question)).toHaveValue("Why us?");
    expect(screen.getByText(m.cv.draftHint)).toBeVisible();

    server.failNext("/ai/answer", 502, { error: "The AI provider is busy." });
    await user.click(screen.getByRole("button", { name: m.cv.questionButton }));
    expect(await screen.findByText("The AI provider is busy.")).toBeVisible();
    expect(screen.getByText(m.cv.draftHint)).toBeVisible();
  });

  it("does not say the CV fits when it lists gaps", () => {
    const nothing = { summary: "", edits: [], gaps: [], left_out: 0 };
    const { rerender } = render(<Advice advice={nothing} />);
    expect(screen.getByText(m.cv.improveNone)).toBeVisible();
    rerender(<Advice advice={{ ...nothing, gaps: ["Python"] }} />);
    expect(screen.queryByText(m.cv.improveNone)).toBeNull();
    expect(screen.getByText(m.cv.improveNoEdits)).toBeVisible();
  });

  it("says when the text stays on this computer", async () => {
    const server = useServer();
    connectAi(server);
    const address = "http://localhost:11434/v1";
    server.ai = { ...server.ai, provider: "open_ai_compatible", base_url: address };
    open("#/cv?job=2");
    expect(await screen.findByText(m.cv.aiPrivacyLocal(address))).toBeVisible();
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

describe("what was typed and not saved", () => {
  const leaveAndReturn = async (user: ReturnType<typeof open>["user"]) => {
    await user.click(screen.getAllByRole("link", { name: m.pages.insights })[0] as Element);
    await screen.findByText(m.insights.funnelTitle);
    await user.click(screen.getAllByRole("link", { name: m.pages.cv })[0] as Element);
  };

  it("is still there after looking at another page, with what the AI wrote", async () => {
    const server = useServer();
    connectAi(server);
    const { user } = open("#/cv");
    await user.selectOptions(await screen.findByLabelText(m.cv.matchSource), m.cv.matchPaste);
    await user.type(screen.getByLabelText(m.cv.pasteLabel), "We need SQL");
    await user.click(screen.getByRole("button", { name: m.cv.compare }));
    await user.click(await screen.findByRole("radio", { name: m.cv.aiTabs.letter }));
    await user.type(screen.getByLabelText(new RegExp(m.cv.letterNotes)), "I live nearby");
    await user.click(screen.getByRole("button", { name: m.cv.letterButton }));
    expect(await screen.findByText(m.cv.draftHint)).toBeVisible();
    await user.click(screen.getByRole("radio", { name: m.cv.aiTabs.question }));
    await user.type(screen.getByLabelText(m.cv.question), "Why us?");

    await leaveAndReturn(user);
    expect(await screen.findByLabelText(m.cv.pasteLabel)).toHaveValue("We need SQL");
    expect(await screen.findByLabelText(m.cv.question)).toHaveValue("Why us?");
    await user.click(screen.getByRole("radio", { name: m.cv.aiTabs.letter }));
    expect(screen.getByLabelText(new RegExp(m.cv.letterNotes))).toHaveValue("I live nearby");
    expect(screen.getByText(m.cv.draftHint)).toBeVisible();
    await user.click(screen.getByRole("button", { name: m.cv.aiDiscard }));
    expect(screen.queryByText(m.cv.draftHint)).toBeNull();
    expect(screen.getByLabelText(new RegExp(m.cv.letterNotes))).toHaveValue("I live nearby");
  });

  it("does not ask about what the AI wrote, which nobody typed", async () => {
    const server = useServer();
    connectAi(server);
    const { user } = open("#/cv?job=2");
    await user.click(await screen.findByRole("button", { name: m.cv.improveButton }));
    await screen.findByText(m.cv.editTitle(1, 3));
    expect(hasUnsaved()).toBe(false);
  });

  it("arrives even when the page was left while the AI was writing", async () => {
    const server = useServer();
    connectAi(server);
    const { user } = open("#/cv?job=2");
    await user.click(await screen.findByRole("radio", { name: m.cv.aiTabs.letter }));
    const release = holdBack((path) => path === "/api/ai/cover-letter");
    await user.click(screen.getByRole("button", { name: m.cv.letterButton }));
    await user.click(screen.getAllByRole("link", { name: m.pages.insights })[0] as Element);
    await screen.findByText(m.insights.funnelTitle);
    release();
    window.location.hash = "#/cv?job=2";
    expect(await screen.findByText(m.cv.draftHint)).toBeVisible();
  });

  it("never reaches the browser's storage, and is asked about before the page closes", async () => {
    useServer("empty");
    const { user } = open("#/cv");
    const closing = () => {
      const event = new Event("beforeunload", { cancelable: true });
      window.dispatchEvent(event);
      return event.defaultPrevented;
    };
    await user.click(await screen.findByText(m.cv.pasteInstead));
    expect(closing()).toBe(false);
    await user.type(screen.getByLabelText(m.cv.pasteCvLabel), "Robin, secret plan");
    expect(closing()).toBe(true);
    await leaveAndReturn(user).catch(() => {});
    expect(JSON.stringify([{ ...localStorage }, { ...sessionStorage }])).not.toContain("secret");

    window.location.hash = "#/cv";
    expect(await screen.findByLabelText(m.cv.pasteCvLabel)).toHaveValue("Robin, secret plan");
    await user.click(screen.getByRole("button", { name: m.cv.pasteCvButton }));
    await screen.findByRole("region", { name: m.cv.scoreTitle });
    expect(closing()).toBe(false);
  });
});

describe("a CV page that stays open", () => {
  it("keeps drafts from a CV that was replaced, and says so", async () => {
    const server = useServer();
    connectAi(server);
    const { user } = open("#/cv?job=2");
    await user.click(await screen.findByRole("button", { name: m.cv.improveButton }));
    await screen.findByText(m.cv.editTitle(1, 3));
    await user.click(screen.getByRole("radio", { name: m.cv.aiTabs.letter }));
    // This one is still being written when the CV is replaced.
    const release = holdBack((path) => path === "/api/ai/cover-letter");
    await user.click(screen.getByRole("button", { name: m.cv.letterButton }));
    const input = screen.getByLabelText(m.cv.replace, { selector: "input" });
    await user.upload(input, new File(["A new CV with SQL"], "new.txt"));
    await screen.findByText("new.txt");
    release();
    await screen.findByText(m.cv.draftHint);
    expect(
      screen.getAllByText(m.cv.olderCv).filter((each) => each.closest("[hidden]") === null),
    ).toHaveLength(1);

    await user.click(screen.getByRole("radio", { name: m.cv.aiTabs.improve }));
    expect(screen.getByText(m.cv.editTitle(1, 3))).toBeVisible();
    expect(screen.queryAllByText(m.cv.before)).toEqual([]);
    expect(screen.getAllByText(m.cv.beforeOlder)).toHaveLength(3);
    await user.click(screen.getByRole("button", { name: m.cv.improveAgain }));
    await waitFor(() => expect(screen.getAllByText(m.cv.before)).toHaveLength(3));
  });

  it("compares with another job when the address names one", async () => {
    const server = useServer();
    open("#/cv?job=2");
    await screen.findByRole("list", { name: m.cv.missing });
    window.location.hash = "#/cv?job=19&name=Senior%20data%20analyst%20at%20Tallgrass%20Insights";
    await waitFor(() =>
      expect(screen.getByLabelText(m.cv.matchSource)).toHaveDisplayValue(
        "Senior data analyst at Tallgrass Insights",
      ),
    );
    await waitFor(() => expect(changes(server).at(-1)?.body).toEqual({ cv_id: 1, job_id: 19 }));
  });
});

describe("several CVs", () => {
  it("has one main CV, and compares with the one that is chosen", async () => {
    const server = useServer();
    const { user } = open("#/cv");
    expect(await screen.findByText(m.cv.main)).toBeVisible();
    expect(screen.queryByLabelText(m.cv.which)).toBeNull();

    const input = screen.getByLabelText(m.cv.addAnother, { selector: "input" });
    await user.upload(input, new File(["Care work and SQL"], "care.txt"));
    const picker = await screen.findByLabelText(m.cv.which);
    await waitFor(() => expect(picker).toHaveDisplayValue("care"));
    await waitFor(() =>
      expect(changes(server).at(-1)).toMatchObject({ path: "/cv/review", body: { cv_id: 1000 } }),
    );
    await user.click(screen.getByRole("button", { name: m.cv.makeMain }));
    await waitFor(() => expect(picker).toHaveDisplayValue(m.cv.mainOption("care")));
  });

  it("keeps what was typed when a name is taken", async () => {
    const server = useServer();
    const first = server.state.cvs[0];
    if (!first) throw new Error("no CV");
    server.state.cvs.push({ ...first, id: 2, name: "Care", is_main: false });
    const { user } = open("#/cv");
    await user.click(await screen.findByRole("button", { name: m.cv.rename }));
    const name = screen.getByLabelText(m.cv.name);
    await user.clear(name);
    await user.type(name, "Care");
    await user.click(screen.getByRole("button", { name: m.common.save }));
    expect(await screen.findByText(/already have a CV called "Care"/)).toBeVisible();
    expect(name).toHaveValue("Care");
  });
});

describe("remembering achievements", () => {
  it("keeps answers as private notes, and never loses what was typed", async () => {
    const server = useServer();
    const { user } = open("#/cv");
    await user.click(await screen.findByRole("button", { name: m.cv.rememberOpen }));
    await user.selectOptions(await screen.findByLabelText(m.cv.workKind), "care");
    const answer = await screen.findByLabelText(/better for the people you cared for/);
    await user.type(answer, "Fewer falls");
    const keep = screen.getAllByRole("button", { name: m.cv.keepNote })[0] as Element;
    await user.click(keep);
    expect(await screen.findByText(m.cv.noteKept)).toBeVisible();
    const text = server.state.cvs[0]?.text;

    // Another window changed the same note.
    const note = server.state.answers.get(1)?.[0];
    if (!note) throw new Error("no note");
    Object.assign(note, { answer: "From elsewhere", updated_at: "2030-01-01T00:00:00Z" });
    await user.type(answer, " on my ward");
    await user.click(keep);
    const note_ = await screen.findByRole("alert");
    expect(note_).toHaveTextContent(m.conflict.now(m.cv.note, "From elsewhere"));
    expect(answer).toHaveValue("Fewer falls on my ward");
    // A second press saves nothing before the user has chosen.
    expect(keep).toBeDisabled();
    await user.click(keep);
    expect(server.state.answers.get(1)?.[0]?.answer).toBe("From elsewhere");
    await user.click(screen.getByRole("button", { name: m.conflict.keepMine }));
    await user.click(keep);
    await waitFor(() =>
      expect(server.state.answers.get(1)?.[0]?.answer).toBe("Fewer falls on my ward"),
    );
    expect(server.state.cvs[0]?.text).toBe(text);
  });

  it("can take the note from another window instead", async () => {
    const server = useServer();
    const ask = "What was better for the people you cared for because of you?";
    const old = { question: ask, answer: "Old", updated_at: "2026-12-01T00:00:00Z" };
    server.state.answers.set(1, [old]);
    const { user } = open("#/cv");
    await user.click(await screen.findByRole("button", { name: m.cv.rememberOpen }));
    await user.selectOptions(await screen.findByLabelText(m.cv.workKind), "care");
    const answer = await screen.findByLabelText(ask);
    await user.type(answer, " words");
    server.state.answers.set(1, [
      { ...old, answer: "From elsewhere", updated_at: "2030-01-01T00:00:00Z" },
    ]);
    await user.click(screen.getAllByRole("button", { name: m.cv.keepNote })[0] as Element);
    await user.click(await screen.findByRole("button", { name: m.conflict.useNewer }));
    expect(answer).toHaveValue("From elsewhere");
    expect(screen.queryByRole("alert")).toBeNull();
    expect(server.state.answers.get(1)?.[0]?.answer).toBe("From elsewhere");
  });

  it("still shows kept and unkept notes after looking at other questions", async () => {
    const server = useServer();
    const { user } = open("#/cv");
    await user.click(await screen.findByRole("button", { name: m.cv.rememberOpen }));
    const kind = await screen.findByLabelText(m.cv.workKind);
    const open_ = async () => {
      await user.selectOptions(kind, "care");
      return screen.findByLabelText(/better for the people you cared for/);
    };
    await user.type(await open_(), "Fewer falls");
    await user.click(screen.getAllByRole("button", { name: m.cv.keepNote })[0] as Element);
    await screen.findByText(m.cv.noteKept);
    await user.selectOptions(kind, "");
    expect(await open_()).toHaveValue("Fewer falls");
    await user.type(await open_(), " at night");
    await user.selectOptions(kind, "");
    expect(await open_()).toHaveValue("Fewer falls at night");
    await user.click(screen.getAllByRole("button", { name: m.cv.keepNote })[0] as Element);
    await waitFor(() =>
      expect(server.state.answers.get(1)?.[0]?.answer).toBe("Fewer falls at night"),
    );
  });
});

describe("a word the user knows", () => {
  it("is only called kept when that worked", async () => {
    const server = useServer();
    server.failNext("/cv/words", 500, { error: "JobHelm could not save that." });
    const { user } = open("#/cv");
    await user.click(await screen.findByRole("button", { name: m.cv.wordRight("clinet") }));
    expect(await screen.findByText("JobHelm could not save that.")).toBeVisible();
    expect(screen.queryByText(m.cv.wordKept("clinet"))).toBeNull();
  });

  it("is not asked about again, and can be removed in Settings", async () => {
    useServer();
    const { user } = open("#/cv");
    await user.click(await screen.findByRole("button", { name: m.cv.wordRight("clinet") }));
    await waitFor(() => expect(screen.queryByText(/Check this word/)).toBeNull());
    window.location.hash = "#/settings?section=data";
    await user.click(await screen.findByRole("button", { name: m.data.forgetWord("clinet") }));
    await waitFor(() => expect(screen.queryByText(m.data.words)).toBeNull());
  });
});
