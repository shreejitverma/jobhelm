import type {
  AiStatus,
  AiUpdate,
  Application,
  ApplicationDraft,
  ApplicationUpdate,
  Asked,
  CvAnswer,
  CvAnswerChange,
  CvFinding,
  CvInfo,
  CvKeyword,
  CvName,
  CvQuestionSet,
  CvReview,
  CvWord,
  Decision,
  ImportField,
  ImportPreview,
  ImportRequest,
  Job,
  JobChoice,
  JobList,
  MailStatus,
  NewBoard,
  NewJob,
  NewMailAccount,
  Overview,
  PastedCv,
  Person,
  PersonChange,
  PersonDraft,
  RefreshStatus,
  Stage,
  StarterBoard,
  SuggestedModel,
} from "../api/types.ts";
import { addDays, daysFromToday, isoDate, parseDate, today } from "../lib/format.ts";
import { emptyDraft, movesForward, SIGNAL_STAGES } from "../lib/stages.ts";
import {
  ADVICE,
  ANSWER,
  COVER_LETTER,
  emptyState,
  fact,
  fullState,
  SAMPLE_CV,
  type State,
  type StoredCv,
} from "./data.ts";
import { EMPLOYERS, type Employer, makeJobs, rulesOf } from "./jobs.ts";

/** A stand-in for the JobHelm server that lives in the page. It keeps the rules of the real one. */
export type MockServer = {
  state: State;
  ai: AiStatus;
  /** Every request, for tests. */
  requests: { method: string; path: string; headers: Headers; body: unknown }[];
  /** Answers the next request to this path with an error, for tests. */
  failNext: (path: string, status: number, body?: unknown) => void;
  handle: (url: URL, init: RequestInit) => Promise<Response>;
};

const CHANGED =
  "This was changed in another window since you opened it. Look at the newest version, then make your change again.";

class Refusal extends Error {
  readonly status: number;
  constructor(message: string, status = 400) {
    super(message);
    this.status = status;
  }
}

const reply = (body: unknown, status = 200) =>
  new Response(JSON.stringify(body), {
    status,
    headers: { "Content-Type": "application/json" },
  });
const done = () => new Response(null, { status: 204 });

const ORDER: Stage[] = ["saved", "applied", "assessment", "interview", "offer", "accepted"];
const CLOSED: Stage[] = ["accepted", "rejected", "withdrawn"];
const ALL: Stage[] = [...ORDER, "rejected", "withdrawn"];
const FILTERS = [
  "text",
  "levels",
  "workplaces",
  "posted_within_days",
  "place",
  "states_pay",
  "elsewhere",
  "include_closed",
  "include_hidden",
  "limit",
  "offset",
];
const MODELS: SuggestedModel[] = [
  { model: "claude-opus-5-6", base_url: "", note: "Recommended for most work." },
  { model: "claude-haiku-5-5", base_url: "", note: "The fastest and cheapest." },
  {
    model: "qwen3:8b",
    base_url: "http://localhost:11434/v1",
    note: "Runs on this computer with Ollama, so nothing leaves it.",
  },
];
const QUESTIONS: CvQuestionSet[] = [
  {
    kind: "care",
    label: "Caring for people",
    jobs: "Nurse, carer, support worker",
    questions: [
      {
        ask: "What was better for the people you cared for because of you?",
        starter: "Cared for [number] people, and [what got better]",
      },
      {
        ask: "What did you teach a new colleague?",
        starter: "Trained [number] new colleagues in [what]",
      },
    ],
  },
  {
    kind: "office",
    label: "Office and administration",
    jobs: "Administrator, coordinator, clerk",
    questions: [
      {
        ask: "What did you make quicker or simpler?",
        starter: "Cut [task] from [time] to [time] by [how]",
      },
    ],
  },
];
const KEYWORDS = [
  "SQL",
  "spreadsheets",
  "dashboards",
  "communication",
  "Python",
  "customers",
  "records",
  "testing",
  "medication",
  "assessment",
  "mentor",
  "Figma",
  "accessibility",
  "TypeScript",
  "driving licence",
  "planning",
];

export function createMockServer(kind: "full" | "empty" = "full"): MockServer {
  const state = kind === "full" ? fullState() : emptyState();
  const failures = new Map<string, { status: number; body: unknown }>();
  let refreshStarted: number | null = null;
  let nextId = 1_000;

  const server: MockServer = {
    state,
    ai: { provider: null, model: null, base_url: null, has_key: false },
    requests: [],
    failNext: (path, status, body) => failures.set(path, { status, body }),
    handle: async (url, init) => {
      const method = init.method ?? "GET";
      const path = url.pathname.replace(/^\/api/, "");
      const headers = new Headers(init.headers);
      const body: unknown =
        typeof init.body === "string" ? JSON.parse(init.body) : (init.body ?? undefined);
      server.requests.push({ method, path, headers, body });

      const failure = failures.get(path);
      if (failure) {
        failures.delete(path);
        return reply(failure.body ?? {}, failure.status);
      }
      if (method !== "GET" && headers.get("X-JobHelm") !== "1") {
        return reply({ error: "This request did not come from JobHelm." }, 403);
      }
      try {
        return await route(method, path, url.searchParams, body);
      } catch (error) {
        if (error instanceof Refusal) return reply({ error: error.message }, error.status);
        throw error;
      }
    },
  };

  const application = (id: number): Application => {
    const found = state.applications.find((each) => each.id === id);
    if (!found) throw new Refusal("That application is no longer here.", 404);
    return found;
  };

  const personOf = (id: number): Person => {
    const found = state.people.find((each) => each.id === id);
    if (!found) throw new Refusal("That person is not here any more.", 404);
    return found;
  };

  /** Links a person to an application, records a request, or takes either back. */
  const relate = (
    method: string,
    applicationId: number,
    personId: number,
    what: string,
    body: unknown,
    seen: string | null,
  ): Response => {
    application(applicationId);
    const person = personOf(personId);
    const others = person.links.filter((each) => each.application_id !== applicationId);
    const link = person.links.find((each) => each.application_id === applicationId);
    if (method === "DELETE") {
      if (person.updated_at !== seen) throw new Refusal(CHANGED, 409);
      person.links = others;
      return done();
    }
    if (method === "POST") {
      state.reminded.add(`${applicationId}-${personId}`);
      if (link) link.reminder_on = null;
      return done();
    }
    const asked_on = what === "asked" ? (body as Asked).asked_on : (link?.asked_on ?? null);
    const isOpen = ["saved", "applied"].includes(application(applicationId).stage);
    if (link?.asked_on !== asked_on) state.reminded.delete(`${applicationId}-${personId}`);
    const isDone = state.reminded.has(`${applicationId}-${personId}`);
    const reminds = asked_on !== null && isOpen && !isDone && daysFromToday(asked_on) >= -21;
    const reminder_on = reminds ? addDays(asked_on, 7) : null;
    person.links = [...others, { application_id: applicationId, asked_on, reminder_on }];
    return reply(person);
  };

  const changedSince = () =>
    new Refusal(
      "This application changed after you opened it, so JobHelm left it as it is. Look at it now, then make your change again.",
      409,
    );

  const checkVersion = (stored: Application, seen: string | null): void => {
    if (stored.updated_at !== seen) throw changedSince();
  };

  const change = (
    id: number,
    draft: ApplicationDraft,
    byEmail: boolean,
    undoes?: string | null,
  ): Application => {
    const before = application(id);
    const now = new Date().toISOString();
    const after = { ...before, ...draft, updated_at: now };
    if (before.stage !== after.stage) {
      const changes = state.history.get(id) ?? [];
      if (undoes) {
        const newest = changes.at(-1);
        const isNewest =
          newest?.at === undoes && newest.from === after.stage && newest.to === before.stage;
        if (!isNewest) throw changedSince();
        state.history.set(id, changes.slice(0, -1));
      } else {
        state.history.set(id, [
          ...changes,
          { from: before.stage, to: after.stage, at: now, by_email: byEmail },
        ]);
      }
    }
    state.applications = state.applications.map((each) => (each.id === id ? after : each));
    return after;
  };

  const mailStatus = (): MailStatus => ({
    accounts: state.accounts,
    last_sync: state.lastSync,
    failures: state.mailFailures,
  });

  const refreshStatus = (): RefreshStatus => {
    const total = state.boards.length;
    if (refreshStarted === null)
      return { running: false, done: 0, total: 0, read: 0, added: 0, skipped: 0, failures: [] };
    const read = Math.min(total, Math.floor((Date.now() - refreshStarted) / 450));
    const failures = state.boards
      .filter((board) => board.error !== null)
      .map((board) => ({ key: board.key, company: board.company, error: board.error ?? "" }));
    return {
      running: read < total,
      done: read,
      total,
      read: read < total ? read : total - failures.length,
      added: 0,
      skipped: 0,
      failures: read < total ? [] : failures,
    };
  };

  const cvOf = (id: number): StoredCv => {
    const found = state.cvs.find((each) => each.id === id);
    if (!found) throw new Refusal("That CV is not here any more.", 404);
    return found;
  };
  const infoOf = ({ text, ...info }: StoredCv): CvInfo => ({
    ...info,
    applications: state.applications.filter((each) => each.cv_id === info.id).length,
    changed_at:
      [info, ...(state.answers.get(info.id) ?? [])]
        .map((each) => each.updated_at)
        .sort()
        .at(-1) ?? info.updated_at,
  });

  const watch = (key: string, company: string) => {
    if (state.boards.some((board) => board.key === key)) {
      throw new Refusal(`You are already watching ${company}.`);
    }
    const jobs = makeJobs().filter((job) => job.source === key);
    const known = new Set(state.jobs.map((job) => job.id));
    state.jobs.push(...jobs.filter((job) => !known.has(job.id)));
    const listed = new Set(jobs.filter((job) => !job.closed_at).map((job) => job.id));
    for (const job of state.jobs) if (listed.has(job.id)) job.closed_at = null;
    const board = {
      key,
      company,
      ...rulesOf(key),
      last_read: null,
      next_read: null,
      open_jobs: jobs.filter((job) => !job.closed_at).length,
      error: null,
      question: null,
    };
    state.boards.push(board);
    return board;
  };

  async function route(
    method: string,
    path: string,
    query: URLSearchParams,
    body: unknown,
  ): Promise<Response> {
    const [, area = "", first = "", second = "", third = "", fourth = ""] = path
      .split("/")
      .map(decodeURIComponent);
    const id = Number(first);
    // `/jobs/7/hidden` has its id second; `/mail/accounts/me@mail.example` has it third.
    const named = ["mail", "cv", "ai", "restore"].includes(area) || path === "/import/preview";
    const pattern = named ? [area, first, second && "*"] : [area, first && "*", second];
    const at = `${method} /${pattern.filter(Boolean).join("/")}`;
    /** Refuses to remove something that is newer than what the page showed. */
    const unchanged = (stored: string | null) => {
      if (query.get("based_on") !== (stored ?? "")) {
        throw new Refusal(CHANGED, 409);
      }
    };

    switch (at) {
      case "GET /health":
        return reply({ app: "jobhelm", version: "0.0.0" });
      case "GET /jobs":
        for (const name of query.keys()) {
          if (!FILTERS.includes(name)) throw new Refusal(`There is no filter called ${name}.`);
        }
        return reply(findJobs(state.jobs, query));
      case "POST /jobs": {
        const { url, text, title, company, location, must_be_new, replace, keep_both } =
          body as NewJob;
        const fits = (each: Job) =>
          !text || (each.title === title && each.company === company && each.source === "added");
        const there = state.jobs.filter((each) => url && each.url === url && fits(each));
        const same = there.find((each) => !text || each.description === text);
        if (!same && there[0] && !replace && !keep_both && !must_be_new) {
          throw new Refusal(
            `JobHelm has ${there[0].title} at ${there[0].company} already, and what you add now is different. Keep both if they are two jobs. Replace it if this is the same job.`,
            409,
          );
        }
        const known = same ?? (replace ? there[0] : undefined);
        if (known && must_be_new) {
          throw new Refusal(
            "This job was added again in the meantime, so nothing was changed.",
            409,
          );
        }
        if (known && (known.source !== "added" || !text)) {
          return reply({ job: known, is_new: false, can_follow: null });
        }
        if (!text) {
          throw new Refusal(
            "This site does not allow apps to read its jobs. Copy the text of the job and paste it here, and JobHelm will keep it.",
            422,
          );
        }
        if (!title?.trim() || !company?.trim()) {
          throw new Refusal("Add the job title and the employer.");
        }
        const now = new Date().toISOString();
        if (known) {
          const again = { ...known, title, company, description: text, described_at: now };
          state.jobs = state.jobs.map((each) => (each === known ? again : each));
          return reply({ job: again, is_new: false, can_follow: null });
        }
        const job: Job = {
          id: nextId++,
          source: "added",
          external_id: `mock-added-${nextId}`,
          company,
          title,
          url: url ?? "",
          location: location ?? "",
          workplace: null,
          level: null,
          posted_on: null,
          description: text,
          pay: null,
          first_seen: now,
          closed_at: null,
          hidden: false,
          described_at: now,
          application_id: null,
          service: "",
          from_feed: false,
          added_by_user: true,
          location_unclear: false,
          other_place: false,
          description_error: null,
        };
        state.jobs.push(job);
        return reply({ job, is_new: true, can_follow: null });
      }
      case "DELETE /jobs/*":
        {
          const job = state.jobs.find((each) => each.id === id && each.source === "added");
          if (!job) throw new Refusal("That job is not here any more.", 404);
          if (job.application_id !== null) {
            throw new Refusal("You have an application for this job. Delete that first.", 409);
          }
          unchanged(job.described_at);
        }
        state.jobs = state.jobs.filter((each) => each.id !== id);
        return done();
      case "GET /jobs/*": {
        const job = state.jobs.find((each) => each.id === id);
        if (!job) throw new Refusal("That job is not here any more. Reload the page.", 404);
        return reply(job);
      }
      case "POST /jobs/*/hidden": {
        const job = state.jobs.find((each) => each.id === id);
        if (!job) throw new Refusal("That job is no longer here.", 404);
        job.hidden = (body as { hidden: boolean }).hidden;
        return done();
      }

      case "GET /boards":
        return reply(state.boards);
      case "POST /boards": {
        const { url, company } = body as NewBoard;
        const entry = EMPLOYERS.find((each) => url === each.key);
        if (entry) return reply(watch(entry.key, entry.name));
        if (/linkedin|indeed/i.test(url)) {
          throw new Refusal(
            "LinkedIn and Indeed do not allow this. Look for the careers page on the employer's own site.",
          );
        }
        if (!/^https:\/\/\S+\.\S+/.test(url)) {
          throw new Refusal(
            "JobHelm does not know this careers page yet. Check the link, or pick an employer from the list.",
          );
        }
        const host = new URL(url).hostname;
        return reply(watch(`greenhouse:${host}`, company ?? host));
      }
      case "DELETE /boards/*":
        state.boards = state.boards.filter((board) => board.key !== first);
        // Its jobs stay and count as closed, since nobody looks at them any more.
        for (const job of state.jobs) {
          if (job.source === first) job.closed_at ??= new Date().toISOString();
        }
        return done();
      case "GET /catalog":
        return reply(EMPLOYERS.map(starter));
      case "GET /employers": {
        const wanted = (query.get("query") ?? "").toLowerCase();
        return reply(
          EMPLOYERS.filter((each) => each.name.toLowerCase().includes(wanted)).map(starter),
        );
      }
      case "POST /refresh":
        refreshStarted = Date.now();
        return reply(refreshStatus(), 202);
      case "GET /refresh": {
        const status = refreshStatus();
        if (!status.running && refreshStarted !== null) {
          const now = new Date().toISOString();
          state.boards = state.boards.map((board) =>
            board.error ? board : { ...board, last_read: now },
          );
        }
        return reply(status);
      }

      case "GET /applications":
        return reply(state.applications);
      case "POST /applications": {
        const draft = body as ApplicationDraft;
        if (!draft.company || !draft.role) throw new Refusal("Add the company and the role.");
        if (draft.job_id && state.applications.some((each) => each.job_id === draft.job_id)) {
          throw new Refusal("You already have an application for this job.", 409);
        }
        const now = new Date().toISOString();
        const added = {
          ...draft,
          id: nextId++,
          created_at: now,
          updated_at: now,
          cv_name: state.cvs.find((each) => each.id === draft.cv_id)?.name ?? null,
        };
        state.applications.push(added);
        state.history.set(added.id, [{ from: null, to: added.stage, at: now, by_email: false }]);
        const job = state.jobs.find((each) => each.id === draft.job_id);
        if (job) job.application_id = added.id;
        return reply(added, 201);
      }
      case "PUT /applications/*": {
        const { updated_at, undoes, ...draft } = body as ApplicationUpdate;
        const before = application(id);
        const fields = Object.keys(draft) as (keyof ApplicationDraft)[];
        if (fields.every((field) => before[field] === draft[field])) return reply(before);
        checkVersion(before, updated_at);
        return reply(change(id, draft, false, undoes));
      }
      case "DELETE /applications/*": {
        checkVersion(application(id), query.get("updated_at"));
        state.applications = state.applications.filter((each) => each.id !== id);
        state.history.delete(id);
        for (const job of state.jobs) if (job.application_id === id) job.application_id = null;
        return done();
      }
      case "GET /applications/*/history":
        return reply(state.history.get(id) ?? []);
      case "PUT /applications/*/people":
      case "DELETE /applications/*/people":
      case "POST /applications/*/people":
        return relate(method, id, Number(third), fourth, body, query.get("based_on"));

      case "GET /people": {
        const company = query.get("company")?.toLowerCase();
        return reply(
          state.people.filter((each) => !company || each.company.toLowerCase() === company),
        );
      }
      case "POST /people": {
        const draft = body as PersonDraft;
        if (!draft.name.trim()) throw new Refusal("Add the person's name.");
        const person: Person = {
          ...draft,
          id: nextId++,
          links: [],
          updated_at: new Date().toISOString(),
        };
        state.people.push(person);
        return reply(person, 201);
      }
      case "PUT /people/*": {
        const { based_on, ...draft } = body as PersonChange;
        const person = personOf(id);
        if (person.updated_at !== based_on) throw new Refusal(CHANGED, 409);
        Object.assign(person, draft, { updated_at: new Date().toISOString() });
        return reply(person);
      }
      case "DELETE /people/*":
        unchanged(personOf(id).updated_at);
        state.people = state.people.filter((each) => each.id !== id);
        return done();

      case "GET /overview":
        return reply(overviewOf(state));

      case "GET /mail":
        return reply(mailStatus());
      case "POST /mail/accounts": {
        const draft = body as NewMailAccount;
        if (draft.password === "wrong") {
          throw new Refusal(
            "The mail server did not accept that password. Check that it is an app password, and paste it again.",
          );
        }
        const host = draft.host ?? `imap.${draft.address.split("@")[1]}`;
        state.accounts.push({
          address: draft.address,
          host,
          port: draft.port ?? 993,
          last_sync: null,
        });
        return reply(mailStatus());
      }
      case "DELETE /mail/accounts/*":
        state.accounts = state.accounts.filter((each) => each.address !== second);
        return done();
      case "POST /mail/sync": {
        const now = new Date().toISOString();
        state.lastSync = now;
        state.accounts = state.accounts.map((each) => ({ ...each, last_sync: now }));
        state.mailFailures = [];
        return reply(mailStatus());
      }
      case "GET /suggestions":
        // Worked out on every read, so a proposal always fits the application as it is now.
        return reply(
          state.suggestions.map((each) => {
            const about = state.applications.find((one) => one.id === each.application_id);
            const stage = SIGNAL_STAGES[each.reply.signal];
            const fits = stage !== null && about && movesForward(about.stage, stage);
            return {
              ...each,
              application_id: about?.id ?? null,
              proposed_stage: fits ? stage : null,
            };
          }),
        );
      case "POST /suggestions/*": {
        const decision = body as Decision;
        if (!state.suggestions.some((each) => each.id === id)) {
          throw new Refusal("You already dealt with this message.", 409);
        }
        if (decision.action === "approve") {
          const target = application(decision.application_id);
          if (target.stage !== decision.stage && !movesForward(target.stage, decision.stage)) {
            throw new Refusal(
              "This would move the application back. If that is right, change its stage on the application itself.",
              409,
            );
          }
          change(target.id, { ...target, stage: decision.stage }, true);
        }
        state.suggestions = state.suggestions.filter((each) => each.id !== id);
        return done();
      }

      case "GET /cvs":
        return reply(
          [...state.cvs].sort((x, y) => Number(y.is_main) - Number(x.is_main)).map(infoOf),
        );
      case "POST /cvs": {
        const { file_name, text } = await arrived(body);
        const cv: StoredCv = {
          id: nextId++,
          name: file_name.replace(/\.\w+$/, "") || "My CV",
          file_name,
          text,
          is_main: state.cvs.length === 0,
          updated_at: new Date().toISOString(),
          applications: 0,
        };
        state.cvs.push(cv);
        return reply(cv, 201);
      }
      case "GET /cvs/*":
        return reply({ ...infoOf(cvOf(id)), text: cvOf(id).text });
      case "PUT /cvs/*": {
        const cv = cvOf(id);
        if (query.get("based_on") !== cv.updated_at) throw new Refusal(CHANGED, 409);
        Object.assign(cv, await arrived(body), { updated_at: new Date().toISOString() });
        return reply(cv);
      }
      case "DELETE /cvs/*": {
        const cv = cvOf(id);
        unchanged(infoOf(cv).changed_at);
        state.cvs = state.cvs.filter((each) => each !== cv);
        const [next] = state.cvs;
        if (cv.is_main && next) next.is_main = true;
        for (const each of state.applications) if (each.cv_id === id) each.cv_id = null;
        return done();
      }
      case "PUT /cvs/*/name": {
        const { name } = body as CvName;
        if (!name.trim()) throw new Refusal("Give the CV a name.");
        if (state.cvs.some((each) => each.name === name && each.id !== id)) {
          throw new Refusal(`You already have a CV called "${name}". Choose another name.`, 409);
        }
        cvOf(id).name = name;
        return reply(infoOf(cvOf(id)));
      }
      case "POST /cvs/*/main":
        for (const each of state.cvs) each.is_main = each.id === id;
        return reply(infoOf(cvOf(id)));
      case "GET /cvs/*/answers":
        return reply(state.answers.get(id) ?? []);
      case "PUT /cvs/*/answers": {
        const { question, answer, based_on } = body as CvAnswerChange;
        const all = state.answers.get(id) ?? [];
        const before = all.find((each) => each.question === question);
        if ((before?.updated_at ?? null) !== based_on) throw new Refusal(CHANGED, 409);
        const rest = all.filter((each) => each !== before);
        const after: CvAnswer | null = answer.trim()
          ? { question, answer: answer.trim(), updated_at: new Date().toISOString() }
          : null;
        state.answers.set(id, after ? [...rest, after] : rest);
        return reply(after);
      }
      case "GET /cv/questions":
        return reply(QUESTIONS);
      case "GET /cv/words":
        return reply(state.words);
      case "POST /cv/words":
        state.words = [...new Set([...state.words, (body as CvWord).word.toLowerCase()])].sort();
        return done();
      case "DELETE /cv/words/*":
        state.words = state.words.filter((each) => each !== second);
        return done();
      case "POST /cv/review":
        return reply(review(state, body as JobChoice));

      case "GET /ai":
        return reply(server.ai);
      case "PUT /ai": {
        const draft = body as AiUpdate;
        const base = draft.base_url?.trim().replace(/\/+$/, "") ?? null;
        const same = server.ai.provider === draft.provider && server.ai.base_url === base;
        const hasKey = draft.provider !== null && (draft.key ? true : same && server.ai.has_key);
        server.ai = {
          provider: draft.provider,
          model: draft.model ?? null,
          base_url: base,
          has_key: hasKey,
        };
        return reply(server.ai);
      }
      case "POST /ai/improve-cv":
      case "POST /ai/cover-letter":
      case "POST /ai/answer":
        if (server.ai.provider === null) throw new Refusal("Set up AI in Settings first.");
        if (first === "improve-cv") return reply(ADVICE);
        return reply(
          first === "cover-letter"
            ? { text: COVER_LETTER, warnings: [fact("number", "ten")] }
            : { text: ANSWER, warnings: [] },
        );
      case "GET /ai/models":
        return reply(MODELS);

      case "POST /import/preview":
        return reply(previewOf(state, body as ImportRequest));
      case "POST /import": {
        const { file_name } = body as ImportRequest;
        const { rows, blocked } = previewOf(state, body as ImportRequest);
        if (blocked) throw new Refusal(blocked);
        const now = new Date().toISOString();
        const importId = nextId++;
        const added = rows.filter((row) => row.skipped === null);
        for (const row of added) {
          const one: Application = {
            ...emptyDraft(),
            company: row.company,
            role: row.role,
            stage: row.stage ?? "saved",
            applied_on: row.applied_on,
            id: nextId++,
            created_at: now,
            updated_at: now,
            cv_name: null,
          };
          state.applications.push(one);
          state.history.set(one.id, [{ from: null, to: one.stage, at: now, by_email: false }]);
          state.imported.push(one.id);
        }
        state.lastImport = { id: importId, file_name, at: now, applications: added.length };
        return reply({ id: importId, added: added.length, duplicates: 0 });
      }
      case "GET /import":
        return reply(state.lastImport);
      case "DELETE /import/*": {
        const removed = state.imported.length;
        state.applications = state.applications.filter((each) => !state.imported.includes(each.id));
        state.imported = [];
        state.lastImport = null;
        return reply({ removed, kept: 0 });
      }
      case "GET /backup":
        return new Response("a backup");
      case "POST /restore/check":
      case "POST /restore": {
        const name = body instanceof File ? body.name : "";
        if (!name.endsWith(".db")) {
          throw new Refusal(
            'This file is not a JobHelm backup. Choose the file you saved with "Save a backup". Nothing was changed.',
          );
        }
        const summary = {
          applications: 12,
          jobs: 340,
          people: 3,
          cvs: 1,
          last_change: new Date().toISOString(),
        };
        return reply(
          first === "check"
            ? summary
            : {
                now: summary,
                previous: "/home/robin/jobhelm/jobhelm-before-restore.db",
                previous_damaged: false,
                reconnect_ai: server.ai.provider !== null,
                reconnect_mail: state.accounts.map((each) => each.address),
              },
        );
      }
      case "POST /quit": {
        const { anyway } = body as { anyway: boolean };
        if (refreshStatus().running && !anyway) {
          throw new Refusal(
            "JobHelm is still checking your job boards. Nothing is lost if you stop now: it checks again next time.",
            409,
          );
        }
        return done();
      }
      case "GET /export":
        return new Response(csv(state.applications), { headers: { "Content-Type": "text/csv" } });
      default:
        return reply({ error: `The mock does not know ${at}.` }, 404);
    }
  }

  return server;
}

function findJobs(jobs: Job[], query: URLSearchParams): JobList {
  const among = (name: string) => query.get(name)?.split(",") ?? [];
  const words = (query.get("text") ?? "")
    .toLowerCase()
    .split(/[\s,]+/)
    .filter(Boolean);
  const levels = among("levels");
  const workplaces = among("workplaces");
  const within = query.get("posted_within_days");
  const place = (query.get("place") ?? "").trim().toLowerCase();
  const known = jobs.some((job) => job.location.toLowerCase().includes(place));
  const elsewhere = (job: Job) => !job.location.toLowerCase().includes(place);
  // "Remote, UK" may or may not be where someone wants to work.
  const unclear = (job: Job) => elsewhere(job) && /remote|anywhere/i.test(job.location);
  const isOther = (job: Job) => place !== "" && known && elsewhere(job) && !unclear(job);
  const fitsElse = jobs
    .filter((job) => {
      const text = `${job.title} ${job.company} ${job.location} ${job.description}`.toLowerCase();
      const date = job.posted_on ?? job.first_seen;
      return (
        words.every((word) => text.includes(word)) &&
        (workplaces.length === 0 || workplaces.includes(job.workplace ?? "")) &&
        (query.get("states_pay") !== "true" || job.pay !== null) &&
        (within === null || daysFromToday(date) >= -Number(within)) &&
        (query.get("include_closed") === "true" || job.closed_at === null) &&
        (query.get("include_hidden") === "true" || !job.hidden)
      );
    })
    .sort((a, b) => (b.posted_on ?? b.first_seen).localeCompare(a.posted_on ?? a.first_seen))
    .sort((a, b) => (place && known ? Number(unclear(a)) - Number(unclear(b)) : 0));
  const showsOther = query.get("elsewhere") === "true";
  const fitting = fitsElse.filter((job) => showsOther || !isOther(job));
  const unstated = levels.length > 0 ? fitting.filter((job) => job.level === null) : [];
  const hasLevel = (job: Job) => levels.length === 0 || levels.includes(job.level ?? "unstated");
  const found = fitting.filter(hasLevel).sort((a, b) => {
    const later = (job: Job) =>
      (isOther(job) ? 4 : 0) +
      (place && known && unclear(job) ? 2 : 0) +
      (levels.length > 0 && !job.level ? 1 : 0);
    return later(a) - later(b);
  });
  const offset = Number(query.get("offset") ?? 0);
  const limit = Number(query.get("limit") ?? 50);
  // SmartRecruiters only gives a description when one job is opened.
  const items = found.slice(offset, offset + limit).map((job) => ({
    ...job,
    description: job.service === "SmartRecruiters" ? "" : job.description,
    location_unclear: place !== "" && known && unclear(job),
    other_place: isOther(job),
  }));
  return {
    items,
    total: found.length,
    unclear: place && known ? found.filter(unclear).length : 0,
    unstated_level: unstated.length,
    elsewhere: fitsElse.filter((job) => isOther(job) && hasLevel(job)).length,
    place_unknown: place !== "" && !known,
  };
}

/** A CV as a file in a form, or as pasted text. */
async function arrived(body: unknown): Promise<{ file_name: string; text: string }> {
  if (body && !(body instanceof FormData)) {
    return { file_name: "", text: (body as PastedCv).text };
  }
  const file = body instanceof FormData ? body.get("file") : null;
  if (!(file instanceof File)) throw new Refusal("No file arrived. Choose it again.");
  const plain = /\.(txt|md)$/i.test(file.name);
  return { file_name: file.name, text: plain ? await file.text() : SAMPLE_CV };
}

const STAGE_WORDS: Record<string, Stage> = {
  saved: "saved",
  applied: "applied",
  interview: "interview",
  rejected: "rejected",
  offer: "offer",
};
const COLUMN_WORDS: Record<string, ImportField> = {
  company: "company",
  role: "role",
  status: "stage",
  date: "applied_on",
};

/** A much simpler reading than the real one: commas only, and dates as they are. */
function previewOf(state: State, request: ImportRequest): ImportPreview {
  const [names = [], ...lines] = request.text
    .trim()
    .split("\n")
    .map((line) => line.split(",").map((cell) => cell.trim()));
  if (lines.length === 0) throw new Refusal("This file has no applications in it.");
  const fields =
    request.columns ?? names.map((name) => COLUMN_WORDS[name.toLowerCase()] ?? "notes");
  const single = ["company", "role", "stage", "applied_on", "url"] satisfies ImportField[];
  const twice = single.find((field) => fields.indexOf(field) !== fields.lastIndexOf(field));
  if (twice) {
    throw new Refusal(
      `Two columns are set as the ${twice}. Choose one, and set the other as notes.`,
    );
  }
  const cell = (line: string[], field: ImportField) => line[fields.indexOf(field)] ?? "";
  const meaning = (word: string) =>
    request.stages?.[word] ?? STAGE_WORDS[word.toLowerCase()] ?? null;
  const words = [...new Set(lines.map((line) => cell(line, "stage")).filter(Boolean))];
  const rows = lines.map((line, index) => {
    const company = cell(line, "company");
    const role = cell(line, "role");
    const known = state.applications.some((each) => each.company === company && each.role === role);
    const anyway = request.add_anyway?.includes(index + 2) ?? false;
    return {
      url: cell(line, "url"),
      found_through: null,
      line: index + 2,
      company,
      role,
      stage: meaning(cell(line, "stage")),
      applied_on: cell(line, "applied_on") || null,
      next_action: "",
      next_action_on: null,
      notes: line.filter((_, at) => fields[at] === "notes").join("\n"),
      skipped: company
        ? known && !anyway
          ? "Looks like an application you already have."
          : null
        : "It has no company.",
      is_copy: known && company !== "",
      remarks: [],
    };
  });
  const to_add = rows.filter((row) => row.skipped === null).length;
  return {
    columns: names.map((name, index) => ({
      name,
      samples: lines.slice(0, 3).map((line) => line[index] ?? ""),
      field: fields[index] ?? "notes",
    })),
    stage_words: words.map((word) => ({
      word,
      count: lines.filter((line) => cell(line, "stage") === word).length,
      stage: meaning(word),
    })),
    date_order: null,
    date_order_needed: false,
    names_needed: false,
    has_names: true,
    rows,
    to_add,
    to_skip: rows.length - to_add,
    blocked: words.some((word) => meaning(word) === null)
      ? "Say what each of your words for a stage means."
      : null,
  };
}

function overviewOf(state: State): Overview {
  const { applications, history } = state;
  const reached = (each: Application) => {
    const stages = [each.stage, ...(history.get(each.id) ?? []).map((change) => change.to)];
    const sent = each.stage === "rejected" || (each.stage === "withdrawn" && each.applied_on);
    return Math.max(sent ? 1 : 0, ...stages.map((stage) => ORDER.indexOf(stage)));
  };
  const furthest = applications.map(reached);
  const funnel = ORDER.map((stage, index) => ({
    stage,
    count: furthest.filter((step) => step >= index).length,
  }));
  const sent = funnel[1]?.count ?? 0;
  const answered = applications.filter((each) =>
    (history.get(each.id) ?? []).some((change) => change.by_email),
  ).length;
  const rate = (count: number) => (sent > 0 ? count / sent : null);
  const open = applications.filter((each) => !CLOSED.includes(each.stage));
  const monday = parseDate(today());
  monday.setDate(monday.getDate() - ((monday.getDay() + 6) % 7));
  return {
    stages: ALL.map((stage) => ({
      stage,
      count: applications.filter((each) => each.stage === stage).length,
    })),
    funnel,
    rates: {
      response: rate(answered),
      interview: rate(funnel[3]?.count ?? 0),
      offer: rate(funnel[4]?.count ?? 0),
      left_out: 0,
      response_left_out: 0,
    },
    due: open
      .filter((each) => each.next_action_on !== null && daysFromToday(each.next_action_on) <= 0)
      .sort((a, b) => (a.next_action_on ?? "").localeCompare(b.next_action_on ?? "")),
    stale: open
      .filter(
        (each) =>
          each.stage !== "saved" && !each.next_action && daysFromToday(each.updated_at) <= -14,
      )
      .map((each) => ({ application: each, quiet_days: -daysFromToday(each.updated_at) }))
      .sort((a, b) => b.quiet_days - a.quiet_days),
    weeks: Array.from({ length: 12 }, (_, index) => {
      const start = addDays(isoDate(monday), (index - 11) * 7);
      const end = addDays(start, 7);
      const inWeek = (date: string | null) => date !== null && date >= start && date < end;
      return {
        starts_on: start,
        applied: applications.filter((each) => inWeek(each.applied_on)).length,
      };
    }),
    undated: 0,
    follow_ups: state.people.flatMap((person) =>
      person.links.flatMap(({ application_id, asked_on }) => {
        const about = applications.find((each) => each.id === application_id);
        const due = asked_on !== null && daysFromToday(asked_on) <= -7;
        if (!about || !due || state.reminded.has(`${application_id}-${person.id}`)) return [];
        const { company, role } = about;
        return [
          { person_id: person.id, name: person.name, application_id, company, role, asked_on },
        ];
      }),
    ),
    sources: {
      counts: [...new Set(applications.map((each) => each.found_through))]
        .filter((way) => way !== null)
        .map((way) => ({
          found_through: way,
          applications: applications.filter((each) => each.found_through === way).length,
          interviews: null,
        })),
      verdict: { kind: "not_enough", needed: 10 },
      left_out: 0,
    },
  };
}

const starter = (each: Employer): StarterBoard => ({
  company: each.name,
  board: each.key,
  fields: each.fields,
  countries: [],
  ...rulesOf(each.key),
});

/** What the real check finds in the sample CV, word for word. */
const FINDINGS: CvFinding[] = [
  {
    code: "spelling",
    group: "writing",
    severity: "high",
    message: 'Spelling: "collegues" should be "colleagues", "Recieved" should be "received".',
    fix: "Correct it, or say that it is right if it is a name. Clean writing is the change with the best evidence that it helps people get hired.",
    where: "Line 15 in WORK HISTORY: - Trained 6 new collegues, and 1 more place",
    places: [
      {
        line: 15,
        section: "WORK HISTORY",
        excerpt: "- Trained 6 new collegues",
      },
      {
        line: 23,
        section: "EDUCATION",
        excerpt: "- Recieved a merit",
      },
    ],
    words: ["collegues", "Recieved"],
    points: 8,
  },
  {
    code: "check_words",
    group: "writing",
    severity: "medium",
    message: 'Check this word: "clinet" (did you mean "client"?).',
    fix: "Correct it if it is a slip. If it is a name or a word of your trade, leave it as it is.",
    where: "Line 14 in WORK HISTORY: - Helped people with daily life at home and clinet visits",
    places: [
      {
        line: 14,
        section: "WORK HISTORY",
        excerpt: "- Helped people with daily life at home and clinet visits",
      },
    ],
    words: ["clinet"],
    points: 2,
  },
  {
    code: "weak_openings",
    group: "writing",
    severity: "low",
    message: '2 points open with words such as "responsible for", which hide what you did.',
    fix: 'Start with the action: "Served 80 guests a night" says more than "Responsible for serving guests".',
    where:
      "Line 11 in WORK HISTORY: - Responsible for weekly reports to managers, and 1 more place",
    places: [
      {
        line: 11,
        section: "WORK HISTORY",
        excerpt: "- Responsible for weekly reports to managers",
      },
      {
        line: 18,
        section: "WORK HISTORY",
        excerpt: "- Worked on tills and stock",
      },
    ],
    words: [],
    points: 3,
  },
  {
    code: "short",
    group: "writing",
    severity: "info",
    message: "Your CV has about 139 words. That can be enough, and it leaves room for more.",
    fix: "If there is more to tell, add what you did and what came of it. Study, projects, volunteering, and caring for family all count.",
    where: "",
    places: [],
    words: [],
    points: 0,
  },
];
const PARTS: [CvFinding["group"], string, number][] = [
  ["contact", "An employer can contact you", 15],
  ["readable", "Software can read the file", 20],
  ["sections", "Sections are easy to find", 15],
  ["dates", "Dates are clear", 10],
  ["writing", "Your writing is clear and correct", 35],
  ["privacy", "Private details are left out", 5],
];

/** Words that name a skill only in some places. */
const BROAD = ["communication", "planning", "mentor"];

/** A job text adds its words to the review, and never changes the score. */
function review(state: State, choice: JobChoice): CvReview {
  const cv = state.cvs.find((each) => each.id === choice.cv_id) ?? state.cvs[0];
  const text = (cv?.text ?? "").toLowerCase();
  const job = state.jobs.find((each) => each.id === choice.job_id);
  const wanted = choice.job_description ?? job?.description;
  const asked = (wanted?.split(/what we need/i)[1] ?? "").toLowerCase().split("\n");
  const importance = (term: string): CvKeyword["importance"] => {
    const line = asked.find((each) => each.includes(term.toLowerCase()));
    if (line === undefined) return "mentioned";
    return line.includes("helpful") ? "preferred" : "required";
  };
  const keywords = KEYWORDS.filter((word) =>
    wanted?.toLowerCase().includes(word.toLowerCase()),
  ).map(
    (term): CvKeyword => ({
      term,
      importance: importance(term),
      confidence: BROAD.includes(term) ? "possible" : "clear",
      in_cv: text.includes(term.toLowerCase()),
      line:
        (cv?.text ?? "")
          .split("\n")
          .find((each) => each.toLowerCase().includes(term.toLowerCase())) ?? null,
      mentions: 1,
      alternatives: [],
      general: term === "driving licence" && text.includes("licence") ? "licence" : null,
    }),
  );
  const clear = keywords.filter((each) => each.confidence === "clear");
  const terms = (all: CvKeyword[], inCv: boolean) =>
    all.filter((each) => each.in_cv === inCv).map((each) => each.term);
  const findings = FINDINGS.filter(
    (each) => each.words.length === 0 || each.words.some((word) => !state.words.includes(word)),
  );
  const groups = PARTS.map(([group, label, possible]) => ({
    group,
    label,
    possible,
    earned: findings
      .filter((each) => each.group === group)
      .reduce((left, each) => left - each.points, possible),
  }));
  return {
    score: groups.reduce((sum, part) => sum + part.earned, 0),
    groups,
    findings,
    matched: terms(keywords, true),
    missing: terms(clear, false),
    possible: terms(
      keywords.filter((each) => each.confidence === "possible"),
      false,
    ),
    job: wanted
      ? {
          keywords,
          coverage:
            clear.length > 0 ? Math.floor((terms(clear, true).length / clear.length) * 100) : null,
          advice:
            "A third to a half is common, and many people get interviews with less. If one does not apply to you, leave it out.",
        }
      : null,
    note: "This score is JobHelm's own guide. It shows how clear and easy to read your CV is, not how good you are at your job. Employers use different systems and people, so no score can promise an interview.",
  };
}

function csv(applications: Application[]): string {
  const cell = (value: string | null) => `"${(value ?? "").replaceAll('"', '""')}"`;
  const rows = applications.map((each) =>
    [each.company, each.role, each.stage, each.applied_on, each.next_action, each.notes]
      .map(cell)
      .join(","),
  );
  return ["company,role,stage,applied_on,next_action,notes", ...rows].join("\r\n");
}
