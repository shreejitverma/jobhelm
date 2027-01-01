import type {
  AiStatus,
  AiUpdate,
  Application,
  ApplicationDraft,
  ApplicationUpdate,
  CatalogEntry,
  CvFinding,
  CvKeyword,
  CvReview,
  Decision,
  Job,
  JobChoice,
  MailStatus,
  NewBoard,
  NewMailAccount,
  Overview,
  PastedCv,
  RefreshStatus,
  Stage,
  SuggestedModel,
} from "../api/types.ts";
import { addDays, daysFromToday, isoDate, parseDate, today } from "../lib/format.ts";
import { movesForward, SIGNAL_STAGES } from "../lib/stages.ts";
import {
  ADVICE,
  ANSWER,
  COVER_LETTER,
  emptyState,
  fact,
  fullState,
  SAMPLE_CV,
  type State,
} from "./data.ts";
import { EMPLOYERS, makeJobs, rulesOf } from "./jobs.ts";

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
    ai: { connected: false, provider: null, model: null, base_url: null, has_key: false },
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
      return { running: false, done: 0, total: 0, added: 0, skipped: 0, failures: [] };
    const read = Math.min(total, Math.floor((Date.now() - refreshStarted) / 450));
    const failures = state.boards
      .filter((board) => board.error !== null)
      .map((board) => ({ key: board.key, company: board.company, error: board.error ?? "" }));
    return {
      running: read < total,
      done: read,
      total,
      added: 0,
      skipped: 0,
      failures: read < total ? [] : failures,
    };
  };

  const watch = (key: string, company: string) => {
    if (state.boards.some((board) => board.key === key)) {
      throw new Refusal(`You are already watching ${company}.`);
    }
    const jobs = makeJobs().filter((job) => job.source === key);
    const known = new Set(state.jobs.map((job) => job.id));
    state.jobs.push(...jobs.filter((job) => !known.has(job.id)));
    const board = {
      key,
      company,
      ...rulesOf(key),
      last_read: null,
      next_read: null,
      open_jobs: jobs.filter((job) => !job.closed_at).length,
      error: null,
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
    const [, area = "", first = "", second = ""] = path.split("/").map(decodeURIComponent);
    const id = Number(first);
    // `/jobs/7/hidden` has its id second; `/mail/accounts/me@mail.example` has it third.
    const named = ["mail", "cv", "ai"].includes(area);
    const pattern = named ? [area, first, second && "*"] : [area, first && "*", second];
    const at = `${method} /${pattern.filter(Boolean).join("/")}`;

    switch (at) {
      case "GET /jobs":
        for (const name of query.keys()) {
          if (!FILTERS.includes(name)) throw new Refusal(`There is no filter called ${name}.`);
        }
        return reply(findJobs(state.jobs, query));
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
        state.jobs = state.jobs.filter((job) => job.source !== first || job.application_id);
        return done();
      case "GET /catalog":
        return reply(
          EMPLOYERS.filter((each) => !rulesOf(each.key).is_feed).map(
            (each): CatalogEntry => ({
              board: each.key,
              company: each.name,
              fields: each.fields,
            }),
          ),
        );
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
        const added = { ...draft, id: nextId++, created_at: now, updated_at: now };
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

      case "GET /cv":
        return reply(state.cv);
      case "PUT /cv": {
        if (body && !(body instanceof FormData)) {
          state.cv = { file_name: "Pasted text", text: (body as PastedCv).text };
          return reply(state.cv);
        }
        const file = body instanceof FormData ? body.get("file") : null;
        if (!(file instanceof File)) throw new Refusal("No file arrived. Choose it again.");
        const plain = /\.(txt|md)$/i.test(file.name);
        state.cv = { file_name: file.name, text: plain ? await file.text() : SAMPLE_CV };
        return reply(state.cv);
      }
      case "POST /cv/review":
        return reply(review(state, body as JobChoice));

      case "GET /ai":
        return reply(server.ai);
      case "PUT /ai": {
        const draft = body as AiUpdate;
        const base = draft.base_url ?? null;
        const same = server.ai.provider === draft.provider && server.ai.base_url === base;
        const hasKey = draft.provider !== null && (draft.key ? true : same && server.ai.has_key);
        server.ai = {
          connected: draft.provider !== null,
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
        if (!server.ai.connected) throw new Refusal("Set up AI in Settings first.");
        if (first === "improve-cv") return reply(ADVICE);
        return reply(
          first === "cover-letter"
            ? { text: COVER_LETTER, warnings: [fact("number", "ten")] }
            : { text: ANSWER, warnings: [] },
        );
      case "GET /ai/models":
        return reply(MODELS);

      case "GET /export":
        return new Response(csv(state.applications), { headers: { "Content-Type": "text/csv" } });
      default:
        return reply({ error: `The mock does not know ${at}.` }, 404);
    }
  }

  return server;
}

function findJobs(jobs: Job[], query: URLSearchParams): { items: Job[]; total: number } {
  const among = (name: string) => query.get(name)?.split(",") ?? [];
  const words = (query.get("text") ?? "")
    .toLowerCase()
    .split(/[\s,]+/)
    .filter(Boolean);
  const levels = among("levels");
  const workplaces = among("workplaces");
  const within = query.get("posted_within_days");
  const found = jobs
    .filter((job) => {
      const text = `${job.title} ${job.company} ${job.location} ${job.description}`.toLowerCase();
      const date = job.posted_on ?? job.first_seen;
      return (
        words.every((word) => text.includes(word)) &&
        (levels.length === 0 || levels.includes(job.level ?? "")) &&
        (workplaces.length === 0 || workplaces.includes(job.workplace ?? "")) &&
        (within === null || daysFromToday(date) >= -Number(within)) &&
        (query.get("include_closed") === "true" || job.closed_at === null) &&
        (query.get("include_hidden") === "true" || !job.hidden)
      );
    })
    .sort((a, b) => (b.posted_on ?? b.first_seen).localeCompare(a.posted_on ?? a.first_seen));
  const offset = Number(query.get("offset") ?? 0);
  const limit = Number(query.get("limit") ?? 50);
  // SmartRecruiters only gives a description when one job is opened.
  const items = found
    .slice(offset, offset + limit)
    .map((job) => (job.service === "SmartRecruiters" ? { ...job, description: "" } : job));
  return { items, total: found.length };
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
  };
}

/** Findings about the sample CV, each with the lines it is about. */
const FINDINGS: CvFinding[] = [
  {
    code: "no_results",
    group: "writing",
    severity: "high",
    message: "Few of your points say what came of your work.",
    fix: "Add a number or a result to your strongest points, such as how many people you helped or what got better.",
    where: "Line 15 in WORK HISTORY: - Helped people with daily life at home, and 1 more place",
    places: [
      { line: 15, section: "WORK HISTORY", excerpt: "- Helped people with daily life at home" },
      { line: 19, section: "WORK HISTORY", excerpt: "- Worked on tills and stock" },
    ],
    points: 8,
  },
  {
    code: "duty_phrase",
    group: "writing",
    severity: "medium",
    message: '"Responsible for" hides what you did.',
    fix: "Start with an action, such as wrote, planned, checked, or led. Then say who it helped.",
    where: "Line 12 in WORK HISTORY: - Responsible for weekly reports to managers",
    places: [
      {
        line: 12,
        section: "WORK HISTORY",
        excerpt: "- Responsible for weekly reports to managers",
      },
    ],
    points: 4,
  },
  {
    code: "phone_format",
    group: "contact",
    severity: "low",
    message: "Your phone number has no area or country code.",
    fix: "Write the whole number, so that anyone can call it.",
    where: "Line 2: robin.ashdown@mail.example | 555 0142 | Leeds",
    places: [{ line: 2, section: "", excerpt: "robin.ashdown@mail.example | 555 0142 | Leeds" }],
    points: 2,
  },
  {
    code: "career_change",
    group: "sections",
    severity: "info",
    message: "Your newest training is near the end.",
    fix: "If you are changing career, you can move it above your work history.",
    where: "",
    places: [],
    points: 0,
  },
];
const PARTS: [CvFinding["group"], string, number][] = [
  ["contact", "An employer can contact you", 15],
  ["readable", "Software can read the file", 20],
  ["sections", "Sections are easy to find", 20],
  ["dates", "Dates are clear", 15],
  ["writing", "Your points show what you did", 15],
  ["length", "The length suits your experience", 10],
  ["privacy", "Private details are left out", 5],
];

/** A job text adds its words to the review, and never changes the score. */
function review(state: State, choice: JobChoice): CvReview {
  const text = (state.cv?.text ?? "").toLowerCase();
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
  ).map((term) => ({
    term,
    importance: importance(term),
    in_cv: text.includes(term.toLowerCase()),
    alternatives: [],
  }));
  const terms = (inCv: boolean) =>
    keywords.filter((each) => each.in_cv === inCv).map((each) => each.term);
  const groups = PARTS.map(([group, label, possible]) => ({
    group,
    label,
    possible,
    earned: FINDINGS.filter((each) => each.group === group).reduce(
      (left, each) => left - each.points,
      possible,
    ),
  }));
  return {
    score: groups.reduce((sum, part) => sum + part.earned, 0),
    groups,
    findings: FINDINGS,
    matched: terms(true),
    missing: terms(false),
    job: wanted
      ? {
          keywords,
          advice: "If you have one of these, show it. If you do not, leave it out.",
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
