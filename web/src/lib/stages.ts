import type { Application, ApplicationDraft, Job, Stage } from "../api/types.ts";
import { today } from "./format.ts";

/** Stages in the order an application moves through them. */
export const OPEN_STAGES = [
  "saved",
  "applied",
  "assessment",
  "interview",
  "offer",
] as const satisfies Stage[];
export const CLOSED_STAGES = ["accepted", "rejected", "withdrawn"] as const satisfies Stage[];
export const ALL_STAGES: readonly Stage[] = [...OPEN_STAGES, ...CLOSED_STAGES];

export function isClosed(stage: Stage): boolean {
  return (CLOSED_STAGES as readonly Stage[]).includes(stage);
}

/** What an email may do: move an application on, never back, and never out of a closed stage. */
export function movesForward(from: Stage, to: Stage): boolean {
  return !isClosed(from) && (isClosed(to) || ALL_STAGES.indexOf(to) > ALL_STAGES.indexOf(from));
}

/** The parts of an application the user can change, ready to send back. */
export function draftOf(application: Application): ApplicationDraft {
  const { job_id, company, role, url, stage, applied_on, next_action, next_action_on, notes } =
    application;
  return { job_id, company, role, url, stage, applied_on, next_action, next_action_on, notes };
}

export function emptyDraft(): ApplicationDraft {
  return {
    job_id: null,
    company: "",
    role: "",
    url: "",
    stage: "applied",
    applied_on: today(),
    next_action: "",
    next_action_on: null,
    notes: "",
  };
}

export function draftFromJob(job: Job, stage: "saved" | "applied"): ApplicationDraft {
  return {
    ...emptyDraft(),
    job_id: job.id,
    company: job.company,
    role: job.title,
    url: job.url,
    stage,
    applied_on: stage === "applied" ? today() : null,
  };
}

/** Moving on from Saved means it was sent, so the date is filled in when it is missing. */
export function withStage(draft: ApplicationDraft, stage: Stage): ApplicationDraft {
  const sent = draft.stage === "saved" && stage !== "saved" && stage !== "withdrawn";
  return { ...draft, stage, applied_on: draft.applied_on ?? (sent ? today() : null) };
}
