import { m } from "../messages.ts";
import type {
  AiStatus,
  AiText,
  AiUpdate,
  Application,
  ApplicationDraft,
  ApplicationUpdate,
  BoardStatus,
  CatalogEntry,
  CvAdvice,
  CvReview,
  Decision,
  Job,
  JobChoice,
  JobQuery,
  MailStatus,
  NewBoard,
  NewMailAccount,
  Overview,
  Page,
  RefreshStatus,
  SavedCv,
  StageChange,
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
type Options = { body?: unknown; file?: File; signal?: AbortSignal | undefined };

async function send(method: Method, path: string, options: Options = {}): Promise<Response> {
  const headers = new Headers({ Accept: "application/json" });
  // The server refuses any change without this header, which other sites cannot send.
  if (method !== "GET") headers.set("X-JobHelm", "1");

  const init: RequestInit = { method, headers, signal: options.signal ?? null };
  if (options.file) {
    const form = new FormData();
    form.append("file", options.file, options.file.name);
    init.body = form;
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

/** Only the fields that narrow the search are sent. */
export function jobQueryString(query: Partial<JobQuery>): string {
  const params = new URLSearchParams();
  const text = query.text?.trim();
  if (text) params.set("text", text);
  if (query.levels?.length) params.set("levels", query.levels.join(","));
  if (query.workplaces?.length) params.set("workplaces", query.workplaces.join(","));
  if (query.posted_within_days != null) {
    params.set("posted_within_days", String(query.posted_within_days));
  }
  if (query.include_closed) params.set("include_closed", "true");
  if (query.include_hidden) params.set("include_hidden", "true");
  if (query.limit != null) params.set("limit", String(query.limit));
  if (query.offset) params.set("offset", String(query.offset));
  const encoded = params.toString();
  return encoded ? `?${encoded}` : "";
}

const segment = encodeURIComponent;

export const api = {
  jobs: (query: Partial<JobQuery>, signal?: AbortSignal) =>
    json<Page<Job>>("GET", `/jobs${jobQueryString(query)}`, { signal }),
  /** With its description, which some boards only give one job at a time. */
  job: (id: number) => json<Job>("GET", `/jobs/${id}`),
  setHidden: (jobId: number, hidden: boolean) =>
    empty("POST", `/jobs/${jobId}/hidden`, { body: { hidden } }),

  boards: () => json<BoardStatus[]>("GET", "/boards"),
  /** `url` is a link or a board key. The server reads the board once first, so this can be slow. */
  addBoard: (board: NewBoard) => json<BoardStatus>("POST", "/boards", { body: board }),
  removeBoard: (key: string) => empty("DELETE", `/boards/${segment(key)}`),
  catalog: () => json<CatalogEntry[]>("GET", "/catalog"),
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
  overview: () => json<Overview>("GET", "/overview"),

  mail: () => json<MailStatus>("GET", "/mail"),
  addMailAccount: (draft: NewMailAccount) =>
    json<MailStatus>("POST", "/mail/accounts", { body: draft }),
  removeMailAccount: (address: string) => empty("DELETE", `/mail/accounts/${segment(address)}`),
  syncMail: () => json<MailStatus>("POST", "/mail/sync"),
  suggestions: () => json<Suggestion[]>("GET", "/suggestions"),
  decide: (id: number, decision: Decision) =>
    empty("POST", `/suggestions/${id}`, { body: decision }),

  /** Null when no CV has been added yet. */
  cv: () => json<SavedCv | null>("GET", "/cv"),
  uploadCv: (file: File) => json<SavedCv>("PUT", "/cv", { file }),
  pasteCv: (text: string) => json<SavedCv>("PUT", "/cv", { body: { text } }),
  reviewCv: (job: JobChoice) => json<CvReview>("POST", "/cv/review", { body: job }),

  ai: () => json<AiStatus>("GET", "/ai"),
  saveAi: (draft: AiUpdate) => json<AiStatus>("PUT", "/ai", { body: draft }),
  aiModels: () => json<SuggestedModel[]>("GET", "/ai/models"),
  improveCv: (job: JobChoice) => json<CvAdvice>("POST", "/ai/improve-cv", { body: job }),
  coverLetter: (job: JobChoice, notes: string) =>
    json<AiText>("POST", "/ai/cover-letter", { body: { ...job, notes } }),
  answer: (job: JobChoice, question: string) =>
    json<AiText>("POST", "/ai/answer", { body: { ...job, question } }),

  exportCsv: async (): Promise<Blob> => (await send("GET", "/export")).blob(),
};
