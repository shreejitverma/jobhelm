import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { formatDate } from "../lib/format.ts";
import { m } from "../messages.ts";
import { changes, open, useServer } from "../test/render.tsx";

const SHEET = `Company,Role,Status,Date
Initech,Clerk,Applied,2026-11-02
Globex,Cook,Ghosted,2026-10-01
,Driver,Applied,2026-10-02
Copperline Electric,Electrician,Applied,2026-10-03`;

describe("bringing in a spreadsheet", () => {
  it("shows everything first, asks what it cannot tell, and can be undone", async () => {
    const server = useServer();
    const before = server.state.applications.length;
    const { user } = open("#/import");
    const input = await screen.findByLabelText(m.importing.choose, { selector: "input" });
    await user.upload(input, new File([SHEET], "jobs.csv"));

    const skipped = within(await screen.findByRole("list", { name: m.importing.skippedTitle(2) }));
    expect(skipped.getByText("It has no company.")).toBeVisible();
    expect(skipped.getByText("Looks like an application you already have.")).toBeVisible();
    // Nothing can be added while an answer is missing.
    expect(screen.queryByRole("button", { name: m.importing.add(2) })).toBeNull();
    expect(server.state.applications).toHaveLength(before);

    await user.selectOptions(screen.getByLabelText(m.importing.wordMeans("Ghosted")), "rejected");
    await user.click(await screen.findByRole("button", { name: m.importing.add(2) }));
    expect(await screen.findByText(m.importing.done(2))).toBeVisible();
    expect(server.state.applications).toHaveLength(before + 2);

    await user.click(screen.getByRole("button", { name: m.importing.undo("2") }));
    await screen.findByRole("heading", { name: m.importing.title });
    expect(server.state.applications).toHaveLength(before);
  });

  it("reads files that older programs saved", async () => {
    const server = useServer();
    const { user } = open("#/import");
    const input = await screen.findByLabelText(m.importing.choose, { selector: "input" });
    // "Café" in Windows-1252.
    const bytes = new Uint8Array([..."Company,Role\nCaf"].map((c) => c.charCodeAt(0)).concat(0xe9));
    await user.upload(input, new File([bytes, ",Cook"], "old.csv"));
    await screen.findByRole("list", { name: m.importing.addedTitle(1) });
    expect(changes(server)[0]?.body).toMatchObject({ text: "Company,Role\nCafé,Cook" });
  });

  it("shows the notes, and adds a copy when the user wants it", async () => {
    const server = useServer();
    const before = server.state.applications.length;
    const { user } = open("#/import");
    const input = await screen.findByLabelText(m.importing.choose, { selector: "input" });
    const sheet = `Company,Role,Pay\nCopperline Electric,Electrician,30 an hour`;
    await user.upload(input, new File([sheet], "jobs.csv"));
    await user.click(
      await screen.findByRole("button", { name: m.importing.anywayLabel(2, false) }),
    );
    const added = within(await screen.findByRole("list", { name: m.importing.addedTitle(1) }));
    expect(added.getByText("30 an hour")).toBeVisible();
    await user.click(screen.getByRole("button", { name: m.importing.add(1) }));
    await screen.findByText(m.importing.done(1));
    expect(server.state.applications).toHaveLength(before + 1);
  });

  it("says when a file cannot be read", async () => {
    const server = useServer();
    const { user } = open("#/import");
    const input = await screen.findByLabelText(m.importing.choose, { selector: "input" });
    const file = new File(["Company,Role"], "jobs.csv");
    file.arrayBuffer = () => Promise.reject(new DOMException("gone", "NotReadableError"));
    await user.upload(input, file);
    expect(await screen.findByText(m.importing.unreadable)).toBeVisible();
    expect(changes(server)).toEqual([]);
  });

  it("asks whether the first row has names when it knows none of them", async () => {
    const server = useServer();
    const { user } = open("#/import");
    const real = server.handle;
    server.handle = async (url, init) => {
      const answer = await real(url, init);
      if (!url.pathname.endsWith("/import/preview")) return answer;
      const asked = JSON.parse(String(init.body)).has_names === undefined;
      return Response.json({ ...(await answer.json()), names_needed: asked });
    };
    const input = await screen.findByLabelText(m.importing.choose, { selector: "input" });
    await user.upload(input, new File(["Acme,Nurse\nBeta,Cook"], "jobs.csv"));
    const question = await screen.findByRole("group", { name: m.importing.hasNames });
    for (const answer of within(question).getAllByRole("radio")) expect(answer).not.toBeChecked();
    expect(screen.getByText(m.importing.firstRow("Acme, Nurse"))).toBeVisible();
    await user.click(within(question).getByRole("radio", { name: m.common.no }));
    await waitFor(() => expect(changes(server).at(-1)?.body).toMatchObject({ has_names: false }));
  });

  it("shows how it read the first row, and all that is in a row it leaves out", async () => {
    const server = useServer();
    const { user } = open("#/import");
    const real = server.handle;
    server.handle = async (url, init) => {
      const answer = await real(url, init);
      if (!url.pathname.endsWith("/import/preview")) return answer;
      const seen = await answer.json();
      const more = {
        skipped: "Looks like line 2.",
        is_copy: true,
        notes: "called Anna, offered 30k",
        url: "https://zed.example/7",
        applied_on: "2026-03-25",
        found_through: "referral",
      };
      seen.rows[1] = { ...seen.rows[1], ...more };
      return Response.json(seen);
    };
    const input = await screen.findByLabelText(m.importing.choose, { selector: "input" });
    await user.upload(input, new File(["Company,Role\nZed,Cook\nZed,Cook"], "jobs.csv"));
    const question = await screen.findByRole("group", { name: m.importing.hasNames });
    expect(within(question).getByRole("radio", { name: m.common.yes })).toBeChecked();
    const skipped = within(await screen.findByRole("list", { name: m.importing.skippedTitle(1) }));
    expect(skipped.getByText("Looks like line 2.")).toBeVisible();
    expect(skipped.getByText("called Anna, offered 30k")).toBeVisible();
    expect(skipped.getByText("https://zed.example/7")).toBeVisible();
    expect(skipped.getByText(formatDate("2026-03-25"))).toBeVisible();
    expect(skipped.getByText(m.importing.found(m.foundThrough.referral))).toBeVisible();
  });

  it("says what to do with an Excel file", async () => {
    const server = useServer();
    const { user } = open("#/import");
    const input = await screen.findByLabelText(m.importing.choose, { selector: "input" });
    input.removeAttribute("accept");
    await user.upload(input, new File(["PK"], "jobs.xlsx"));
    expect(await screen.findByText(m.importing.notCsv)).toBeVisible();
    expect(changes(server)).toEqual([]);
  });
});

describe("going back to a backup", () => {
  it("checks the file, says what it holds, and only then asks", async () => {
    const server = useServer();
    const { user } = open("#/settings?section=data");
    const input = await screen.findByLabelText(m.backup.chooseFile, { selector: "input" });
    await user.upload(input, new File(["x"], "jobhelm-backup.db"));
    const question = within(await screen.findByRole("alertdialog"));
    expect(question.getByText(/It holds 12 applications, 340 jobs, and 3 people/)).toBeVisible();
    expect(changes(server).map(({ path }) => path)).toEqual(["/restore/check"]);
    await user.click(question.getByRole("button", { name: m.backup.restore }));
    expect(await screen.findByText(m.backup.doneTitle)).toBeVisible();
    expect(screen.getByText(/jobhelm-before-restore/)).toBeVisible();
  });
});

it("makes it plain that an answer is missing, and leads to the question", async () => {
  useServer();
  const { user } = open("#/import");
  const input = await screen.findByLabelText(m.importing.choose, { selector: "input" });
  const rows = "Company,Role,Status\nBluebell Cafe,Cook,Zzyzx";
  await user.upload(input, new File([rows], "jobs.csv", { type: "text/csv" }));
  const word = await screen.findByLabelText(m.importing.wordMeans("Zzyzx"));
  expect(screen.getByText(m.importing.waiting)).toBeVisible();
  await user.click(screen.getByRole("button", { name: m.importing.answer }));
  expect(word).toHaveFocus();
  await user.selectOptions(word, "applied");
  await waitFor(() => expect(screen.queryByText(m.importing.waiting)).toBeNull());
});

describe("licenses", () => {
  it("are behind a link, since they fill a book", async () => {
    useServer();
    open("#/settings?section=data");
    const link = await screen.findByRole("link", { name: new RegExp(m.data.licenses) });
    expect(link).toHaveAttribute("href", "/api/licenses");
  });
});
