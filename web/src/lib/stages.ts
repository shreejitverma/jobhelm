import type { Application, ApplicationDraft, Job, Signal, Stage } from "../api/types.ts";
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

/** The stage that an email suggests, as the server reads its signal. */
export const SIGNAL_STAGES: Record<Signal, Stage | null> = {
  received: "applied",
  assessment: "assessment",
  interview: "interview",
  offer: "offer",
  rejection: "rejected",
  other: null,
};

/** What an email may do: move an application on, never back, and never out of a closed stage. */
export function movesForward(from: Stage, to: Stage): boolean {
  return !isClosed(from) && (isClosed(to) || ALL_STAGES.indexOf(to) > ALL_STAGES.indexOf(from));
}

/** True when an application in the first stage has been through the second, or is in it. */
export function hasReached(stage: Stage, past: Stage): boolean {
  if (stage === past) return true;
  if (past === "applied") return isSent(stage);
  // Many applications go to an interview without a test, so a later one is news.
  if (past === "assessment") return false;
  return (
    !isClosed(stage) && !isClosed(past) && ALL_STAGES.indexOf(stage) > ALL_STAGES.indexOf(past)
  );
}

/** The parts of an application the user can change, ready to send back. */
export function draftOf(application: Application): ApplicationDraft {
  // Whatever the server adds to an application is taken off, so a new field the user can set is
  // sent back by itself and never lost.
  const { id, created_at, updated_at, cv_name, ...draft } = application;
  return draft;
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
    found_through: null,
    worked_there_before: false,
    cv_id: null,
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
    found_through: foundThrough(job),
  };
}

/** JobHelm knows where it read a job. For one the user added, only they know. */
function foundThrough(job: Job): ApplicationDraft["found_through"] {
  if (job.added_by_user) return null;
  return job.from_feed ? "job_board" : "employer_site";
}

/** True in stages that say nothing about whether it was sent. */
const mayBeUnsent = (stage: Stage) => stage === "saved" || stage === "withdrawn";

/** A day that JobHelm filled in as the day it was sent, and whether it has been stored as sent. */
export type FilledIn = { day: string | null; wasSent: boolean };

/**
 * Moving on from Saved means it was sent, so the date is filled in when it is missing. Going back
 * to Saved means it was not, so a date that was only filled in goes again. One that the user typed
 * stays. Withdrawing an application that was sent does not undo that.
 */
export function withStage(
  draft: ApplicationDraft,
  stage: Stage,
  filledIn: FilledIn = { day: null, wasSent: false },
): ApplicationDraft {
  const unsent = stage === "saved" || (stage === "withdrawn" && !filledIn.wasSent);
  if (unsent && draft.applied_on === filledIn.day) return { ...draft, stage, applied_on: null };
  const sent = mayBeUnsent(draft.stage) && !mayBeUnsent(stage);
  return { ...draft, stage, applied_on: draft.applied_on ?? (sent ? today() : null) };
}

/** True when an application in this stage was sent. */
export function isSent(stage: Stage): boolean {
  return !mayBeUnsent(stage);
}
