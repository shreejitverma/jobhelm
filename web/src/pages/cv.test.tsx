import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { Advice } from "../app/ai-help.tsx";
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
    expect(score.getByText(m.cv.scoreOf(84))).toBeInTheDocument();
    expect(score.getByText("21 of 35")).toBeVisible();
    expect(score.getByText(/JobHelm's own guide/)).toBeVisible();
    const urgent = within(screen.getByRole("region", { name: m.severities.high }));
    expect(urgent.getByText(/Add a number or a result/)).toBeVisible();
    expect(urgent.getByText(m.cv.cost(8))).toBeVisible();
    const places = within(urgent.getByRole("list", { name: m.cv.places }));
    expect(places.getAllByRole("listitem")).toHaveLength(2);
    expect(places.getByText(m.cv.place(19, "WORK HISTORY"))).toBeVisible();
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
    expect(screen.queryByText(/% of what JobHelm/)).toBeNull();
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
    expect(screen.getByText(/If you have one of these, show it/)).toBeVisible();
    expect(screen.getByText(/shows \d+% of what JobHelm picked out/)).toBeVisible();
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
    expect(await screen.findByText(/changed in another window/)).toBeVisible();
    expect(answer).toHaveValue("Fewer falls on my ward");
    await user.click(keep);
    await waitFor(() =>
      expect(server.state.answers.get(1)?.[0]?.answer).toBe("Fewer falls on my ward"),
    );
    expect(server.state.cvs[0]?.text).toBe(text);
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
    await user.click(await screen.findByRole("button", { name: m.cv.wordRight("rota") }));
    expect(await screen.findByText("JobHelm could not save that.")).toBeVisible();
    expect(screen.queryByText(m.cv.wordKept("rota"))).toBeNull();
  });

  it("is not asked about again, and can be removed in Settings", async () => {
    useServer();
    const { user } = open("#/cv");
    await user.click(await screen.findByRole("button", { name: m.cv.wordRight("rota") }));
    await waitFor(() => expect(screen.queryByText(/Check this word/)).toBeNull());
    window.location.hash = "#/settings?section=data";
    await user.click(await screen.findByRole("button", { name: m.data.forgetWord("rota") }));
    await waitFor(() => expect(screen.queryByText(m.data.words)).toBeNull());
  });
});
