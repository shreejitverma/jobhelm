import { m } from "../messages.ts";
import type {
  AddedJob,
  AiStatus,
  AiText,
  AiUpdate,
  Application,
  ApplicationDraft,
  ApplicationUpdate,
  Asked,
  BackupSummary,
  BoardStatus,
  CvAdvice,
  CvAnswer,
  CvAnswerChange,
  CvInfo,
  CvQuestionSet,
  CvReview,
  Decision,
  ImportDone,
  ImportPreview,
  ImportRecord,
  ImportRequest,
  ImportUndone,
  Job,
  JobChoice,
  JobList,
  JobQuery,
  MailStatus,
  NewBoard,
  NewJob,
  NewMailAccount,
  Overview,
  Person,
  PersonChange,
  PersonDraft,
  RefreshStatus,
  RestoreDone,
  SavedCv,
  StageChange,
  StarterBoard,
  SuggestedModel,
  Suggestion,
} from "./types.ts";

/** A failed request. `message` is always a plain sentence that can be shown as it is. */
export class ApiError extends Error {
  /** The HTTP status, or 0 when JobHelm did not answer at all. */
  readonly status: number;

  constructor(message: string, status: number) {
    super(message);
    this.name = "ApiError";
    this.status = status;
  }

  get unreachable(): boolean {
    return this.status === 0;
  }
}

/** True when the request did not fit with what is stored now. */
export function isConflict(error: unknown): boolean {
  return error instanceof ApiError && error.status === 409;
}

/** Turns anything thrown into a sentence for the user. */
export function messageOf(error: unknown): string {
  return error instanceof ApiError ? error.message : m.errors.unexpected;
}

type Method = "GET" | "POST" | "PUT" | "DELETE";
type Options = {
  body?: unknown;
  file?: File;
  /** A file sent as it is, without a form around it. */
  raw?: Blob;
  signal?: AbortSignal | undefined;
};

async function send(method: Method, path: string, options: Options = {}): Promise<Response> {
  const headers = new Headers({ Accept: "application/json" });
  // The server refuses any change without this header, which other sites cannot send.
  if (method !== "GET") headers.set("X-JobHelm", "1");

  const init: RequestInit = { method, headers, signal: options.signal ?? null };
  if (options.file) {
    const form = new FormData();
    form.append("file", options.file, options.file.name);
    init.body = form;
  } else if (options.raw) {
    init.body = options.raw;
  } else if (options.body !== undefined) {
    headers.set("Content-Type", "application/json");
    init.body = JSON.stringify(options.body);
  }

  let response: Response;
  try {
    response = await fetch(`/api${path}`, init);
  } catch (error) {
    if (options.signal?.aborted) throw error;
    throw new ApiError(m.errors.unreachable, 0);
  }
  if (!response.ok) throw new ApiError(await errorText(response), response.status);
  return response;
}

async function errorText(response: Response): Promise<string> {
  try {
    const body: unknown = await response.json();
    if (typeof body === "object" && body !== null && "error" in body) {
      if (typeof body.error === "string" && body.error.trim() !== "") return body.error;
    }
  } catch {
    // Not JSON: fall through to a message chosen by status.
  }
  if (response.status === 404) return m.errors.notFound;
  if (response.status === 413) return m.errors.tooLarge;
  return m.errors.server;
}

async function json<T>(method: Method, path: string, options?: Options): Promise<T> {
  const response = await send(method, path, options);
  try {
    return (await response.json()) as T;
  } catch (error) {
    if (options?.signal?.aborted) throw error;
    throw new ApiError(m.errors.server, response.status);
  }
}

async function empty(method: Method, path: string, options?: Options): Promise<void> {
  await send(method, path, options);
}

/** What to look for among the stored jobs. `place` is as the user typed it. */
export type JobSearch = JobQuery & { place: string };

/** Only the fields that narrow the search are sent. */
export function jobQueryString(query: Partial<JobSearch>): string {
  const params = new URLSearchParams();
  const text = query.text?.trim();
  if (text) params.set("text", text);
  // Jobs that state no level are asked for as if that were a level.
  const levels = [...(query.levels ?? []), ...(query.unstated_level ? ["unstated"] : [])];
  if (levels.length > 0) params.set("levels", levels.join(","));
  if (query.workplaces?.length) params.set("workplaces", query.workplaces.join(","));
  if (query.posted_within_days != null) {
    params.set("posted_within_days", String(query.posted_within_days));
  }
  const place = query.place?.trim();
  if (place) params.set("place", place);
  if (query.states_pay) params.set("states_pay", "true");
  if (query.elsewhere) params.set("elsewhere", "true");
  if (query.include_closed) params.set("include_closed", "true");
  if (query.include_hidden) params.set("include_hidden", "true");
  if (query.limit != null) params.set("limit", String(query.limit));
  if (query.offset) params.set("offset", String(query.offset));
  const encoded = params.toString();
  return encoded ? `?${encoded}` : "";
}

const segment = encodeURIComponent;

/** A CV as a file or as pasted text. */
export type CvContent = File | string;
const sent = (content: CvContent): Options =>
  typeof content === "string" ? { body: { text: content } } : { file: content };

const basedOn = (seen: string | null) => `?${new URLSearchParams({ based_on: seen ?? "" })}`;

export const api = {
  /** The cheapest question there is, to find out whether JobHelm answers. */
  health: () => empty("GET", "/health"),

  jobs: (query: Partial<JobSearch>, signal?: AbortSignal) =>
    json<JobList>("GET", `/jobs${jobQueryString(query)}`, { signal }),
  /** With its description, which some boards only give one job at a time. */
  job: (id: number) => json<Job>("GET", `/jobs/${id}`),
  addJob: (job: NewJob) => json<AddedJob>("POST", "/jobs", { body: job }),
  /** Only for jobs the user added. */
  // Removing something fails with status 409 when it changed after the version the user saw.
  removeJob: (job: Job) => empty("DELETE", `/jobs/${job.id}${basedOn(job.described_at)}`),
  setHidden: (jobId: number, hidden: boolean) =>
    empty("POST", `/jobs/${jobId}/hidden`, { body: { hidden } }),

  boards: () => json<BoardStatus[]>("GET", "/boards"),
  /** `url` is a link or a board key. The server reads the board once first, so this can be slow. */
  addBoard: (board: NewBoard) => json<BoardStatus>("POST", "/boards", { body: board }),
  removeBoard: (key: string) => empty("DELETE", `/boards/${segment(key)}`),
  catalog: () => json<StarterBoard[]>("GET", "/catalog"),
  searchEmployers: (query: string) =>
    json<StarterBoard[]>("GET", `/employers?${new URLSearchParams({ query })}`),
  startRefresh: () => json<RefreshStatus>("POST", "/refresh"),
  refreshStatus: () => json<RefreshStatus>("GET", "/refresh"),

  applications: () => json<Application[]>("GET", "/applications"),
  addApplication: (draft: ApplicationDraft) =>
    json<Application>("POST", "/applications", { body: draft }),
  /** Fails with status 409 when the application has changed since `updated_at`. */
  updateApplication: (id: number, update: ApplicationUpdate) =>
    json<Application>("PUT", `/applications/${id}`, { body: update }),
  /** Fails with status 409 when the application has changed since `updatedAt`. */
  deleteApplication: (id: number, updatedAt: string) =>
    empty("DELETE", `/applications/${id}?updated_at=${segment(updatedAt)}`),
  history: (id: number) => json<StageChange[]>("GET", `/applications/${id}/history`),
  people: () => json<Person[]>("GET", "/people"),
  peopleAt: (company: string) =>
    json<Person[]>("GET", `/people?${new URLSearchParams({ company })}`),
  addPerson: (draft: PersonDraft) => json<Person>("POST", "/people", { body: draft }),
  updatePerson: (id: number, change: PersonChange) =>
    json<Person>("PUT", `/people/${id}`, { body: change }),
  deletePerson: (id: number, seen: string) => empty("DELETE", `/people/${id}${basedOn(seen)}`),
  linkPerson: (application: number, person: number) =>
    json<Person>("PUT", `/applications/${application}/people/${person}`, { body: {} }),
  unlinkPerson: (application: number, person: Person) =>
    empty(
      "DELETE",
      `/applications/${application}/people/${person.id}${basedOn(person.updated_at)}`,
    ),
  setAsked: (application: number, person: number, asked: Asked) =>
    json<Person>("PUT", `/applications/${application}/people/${person}/asked`, { body: asked }),
  finishFollowUp: (application: number, person: number) =>
    empty("POST", `/applications/${application}/people/${person}/followed-up`),
  overview: () => json<Overview>("GET", "/overview"),

  mail: () => json<MailStatus>("GET", "/mail"),
  addMailAccount: (draft: NewMailAccount) =>
    json<MailStatus>("POST", "/mail/accounts", { body: draft }),
  removeMailAccount: (address: string) => empty("DELETE", `/mail/accounts/${segment(address)}`),
  syncMail: () => json<MailStatus>("POST", "/mail/sync"),
  suggestions: () => json<Suggestion[]>("GET", "/suggestions"),
  decide: (id: number, decision: Decision) =>
    empty("POST", `/suggestions/${id}`, { body: decision }),

  /** The main one comes first. */
  cvs: () => json<CvInfo[]>("GET", "/cvs"),
  cv: (id: number) => json<SavedCv>("GET", `/cvs/${id}`),
  addCv: (content: CvContent) => json<SavedCv>("POST", "/cvs", sent(content)),
  replaceCv: (cv: CvInfo, content: CvContent) =>
    json<SavedCv>(
      "PUT",
      `/cvs/${cv.id}?${new URLSearchParams({ based_on: cv.updated_at })}`,
      sent(content),
    ),
  renameCv: (id: number, name: string) =>
    json<CvInfo>("PUT", `/cvs/${id}/name`, { body: { name } }),
  setMainCv: (id: number) => json<CvInfo>("POST", `/cvs/${id}/main`),
  cvQuestions: () => json<CvQuestionSet[]>("GET", "/cv/questions"),
  cvAnswers: (id: number) => json<CvAnswer[]>("GET", `/cvs/${id}/answers`),
  setCvAnswer: (id: number, change: CvAnswerChange) =>
    json<CvAnswer | null>("PUT", `/cvs/${id}/answers`, { body: change }),
  acceptedWords: () => json<string[]>("GET", "/cv/words"),
  acceptWord: (word: string) => empty("POST", "/cv/words", { body: { word } }),
  forgetWord: (word: string) => empty("DELETE", `/cv/words/${segment(word)}`),
  deleteCv: (cv: CvInfo) => empty("DELETE", `/cvs/${cv.id}${basedOn(cv.changed_at)}`),
  reviewCv: (job: JobChoice) => json<CvReview>("POST", "/cv/review", { body: job }),

  ai: () => json<AiStatus>("GET", "/ai"),
  saveAi: (draft: AiUpdate) => json<AiStatus>("PUT", "/ai", { body: draft }),
  aiModels: () => json<SuggestedModel[]>("GET", "/ai/models"),
  improveCv: (job: JobChoice) => json<CvAdvice>("POST", "/ai/improve-cv", { body: job }),
  coverLetter: (job: JobChoice, notes: string) =>
    json<AiText>("POST", "/ai/cover-letter", { body: { ...job, notes } }),
  answer: (job: JobChoice, question: string) =>
    json<AiText>("POST", "/ai/answer", { body: { ...job, question } }),

  previewImport: (request: ImportRequest) =>
    json<ImportPreview>("POST", "/import/preview", { body: request }),
  runImport: (request: ImportRequest) => json<ImportDone>("POST", "/import", { body: request }),
  lastImport: () => json<ImportRecord | null>("GET", "/import"),
  undoImport: (id: number) => json<ImportUndone>("DELETE", `/import/${id}`),
  backup: async (): Promise<Blob> => (await send("GET", "/backup")).blob(),
  checkBackup: (file: File) => json<BackupSummary>("POST", "/restore/check", { raw: file }),
  restore: (file: File) => json<RestoreDone>("POST", "/restore", { raw: file }),
  quit: (anyway: boolean) => empty("POST", "/quit", { body: { anyway } }),
  licensesAddress: "/api/licenses",

  exportCsv: async (): Promise<Blob> => (await send("GET", "/export")).blob(),
};
