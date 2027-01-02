import { useCallback, useMemo } from "react";
import { api, isConflict, messageOf } from "../api/client.ts";
import { invalidate, peekResource, setResource, useResource } from "../api/store.ts";
import type {
  Application,
  ApplicationDraft,
  BoardStatus,
  Job,
  MailStatus,
  Stage,
} from "../api/types.ts";
import { navigate } from "../lib/router.ts";
import { draftFromJob, draftOf, isSent, withStage } from "../lib/stages.ts";
import { m } from "../messages.ts";
import { useNotify } from "../ui/toast.tsx";
import { differences } from "./conflict.tsx";

export const useApplications = () => useResource("applications", api.applications);
export const useOverview = () => useResource("overview", api.overview);
export const useSuggestions = () => useResource("suggestions", api.suggestions);
export const useBoards = () => useResource("boards", api.boards);
export const useCatalog = () => useResource("catalog", api.catalog);
export const useMail = () => useResource("mail", api.mail);
export const useCvs = () => useResource("cvs", api.cvs);
export const useCv = (id: number | null) =>
  useResource(id === null ? null : `cv?${id}`, () => api.cv(id ?? 0));
export const usePeople = () => useResource("people", api.people);
/** People at a company, however its name is written. An empty name loads nothing. */
export const usePeopleAt = (company: string) =>
  useResource(company.trim() ? `people?at=${company.trim()}` : null, () =>
    api.peopleAt(company.trim()),
  );
export const useLastImport = () => useResource("import", api.lastImport);
export const useAi = () => useResource("ai", api.ai);
export const useAiModels = () => useResource("ai-models", api.aiModels);
/** One job with its description. A null id loads nothing. */
export const useJob = (id: number | null) =>
  useResource(id === null ? null : `jobs?id=${id}`, () => api.job(id ?? 0));
export const useHistory = (id: number) =>
  useResource(
    `history?${id}`,
    useCallback(() => api.history(id), [id]),
  );

const HOUR_MS = 3_600_000;
/** How long a check counts. JobHelm never checks by itself, so after this it cannot know. */
const MAIL_COUNTS_FOR_MS = 24 * HOUR_MS;
const BOARDS_COUNT_FOR_MS = 48 * HOUR_MS;

/** What can be said after looking somewhere: only `read` means that no news is no news. */
export type Check =
  | { state: "none" | "failed" | "unchecked" | "read" }
  /** The time of the oldest check. */
  | { state: "old"; since: string };

function checkOf(times: (string | null)[], failed: boolean, countsFor: number): Check {
  if (times.length === 0) return { state: "none" };
  if (failed) return { state: "failed" };
  const known = times.filter((time) => time !== null);
  if (known.length < times.length) return { state: "unchecked" };
  const since = known.reduce((a, b) => (Date.parse(a) < Date.parse(b) ? a : b));
  return Date.now() - Date.parse(since) > countsFor ? { state: "old", since } : { state: "read" };
}

/** Whether "no new emails" can be said. */
export function mailCheck(mail: MailStatus): Check {
  const failed = mail.failures.length > 0;
  return checkOf(
    mail.accounts.map((each) => each.last_sync),
    failed,
    MAIL_COUNTS_FOR_MS,
  );
}

/** Whether "no new jobs" can be said. A job can be missing when a board failed or was not read. */
export function boardsCheck(boards: BoardStatus[]): Check {
  const failed = boards.some((each) => each.error !== null);
  return checkOf(
    boards.map((each) => each.last_read),
    failed,
    BOARDS_COUNT_FOR_MS,
  );
}

/** Everything that depends on an application. */
export function applicationsChanged(): Promise<void> {
  return invalidate("applications", "overview", "history", "jobs", "people", "cvs", "suggestions");
}

/** Shows an application as the server just stored it, without waiting for a reload. */
export function showApplication(stored: Application): void {
  const all = peekResource<Application[]>("applications");
  if (!all) return;
  const isKnown = all.some((each) => each.id === stored.id);
  setResource(
    "applications",
    isKnown ? all.map((each) => (each.id === stored.id ? stored : each)) : [...all, stored],
  );
}

/** Stops showing an application that was deleted. */
export function forgetApplication(id: number): void {
  const all = peekResource<Application[]>("applications");
  if (all) {
    setResource(
      "applications",
      all.filter((each) => each.id !== id),
    );
  }
}

/**
 * Finds the application for a job. The applications know it first: reading one job again can wait
 * for its board.
 */
export function useApplicationId(): (job: Job) => number | null {
  const applications = useApplications().data;
  return (job) =>
    applications
      ? (applications.find((each) => each.job_id === job.id)?.id ?? null)
      : job.application_id;
}

/** Days that JobHelm filled in as the day an application was sent, by application. */
const filledDays = new Map<number, string>();
export const filledDay = (id: number): string | null => filledDays.get(id) ?? null;
export function rememberFilledDay(id: number, day: string | null): void {
  if (day) filledDays.set(id, day);
  else filledDays.delete(id);
}

/** For each application that is being saved: how it is stored once that has ended. */
const saving = new Map<number, Promise<Application>>();

/** Changes to applications and jobs, each with its message and, where it can be, an Undo. */
export function useTracker() {
  const notify = useNotify();

  return useMemo(() => {
    /**
     * Saves the draft and shows it at once, and puts the old one back if the server refuses. An
     * Undo names the change it `undoes` by the `updated_at` which that change gave.
     */
    const save = async (
      application: Application,
      draft: ApplicationDraft,
      undoes: string | null = null,
    ): Promise<Application | undefined> => {
      const { id } = application;
      let stored = application;
      // A quick second change is made from the first, which the page shows before it is saved.
      const attempt = (saving.get(id) ?? Promise.resolve(application)).then((before) => {
        stored = before;
        return api.updateApplication(id, { ...draft, updated_at: before.updated_at, undoes });
      });
      const ended = attempt.catch(() => stored);
      saving.set(id, ended);
      showApplication({ ...application, ...draft });
      const isLast = () => saving.get(id) === ended;
      try {
        const saved = await attempt;
        if (isLast()) {
          showApplication(saved);
          void applicationsChanged();
        }
        return saved;
      } catch (error) {
        if (isLast()) showApplication(stored);
        if (isConflict(error)) {
          notify.problem(m.application.changedElsewhere(application.company));
          void applicationsChanged();
        } else {
          notify.problem(messageOf(error));
        }
        return undefined;
      } finally {
        if (isLast()) saving.delete(id);
      }
    };

    /** Puts back what one change replaced. Later changes to other fields, such as new notes, stay. */
    const undo = async (before: Application, after: Application): Promise<void> => {
      try {
        await saving.get(before.id);
        const all = await api.applications();
        const now = all.find((each) => each.id === before.id);
        const replaced = differences(draftOf(before), draftOf(after));
        const fields = Object.keys(replaced) as (keyof ApplicationDraft)[];
        if (!now || fields.some((field) => now[field] !== after[field])) {
          notify.problem(m.application.changedElsewhere(before.company));
          await applicationsChanged();
          return;
        }
        const draft = { ...draftOf(now), ...replaced };
        if (await save(now, draft, after.updated_at)) notify.say(m.common.undone);
      } catch (error) {
        notify.problem(messageOf(error));
      }
    };

    const saveWithUndo = async (
      application: Application,
      draft: ApplicationDraft,
      message: string,
    ): Promise<void> => {
      const saved = await save(application, draft);
      if (!saved) return;
      notify.say(message, {
        label: m.common.undo,
        run: () => void undo(application, saved),
      });
    };

    return {
      move: async (application: Application, stage: Stage): Promise<void> => {
        if (application.stage === stage) return;
        const { id, company, applied_on } = application;
        const draft = withStage(draftOf(application), stage, {
          day: filledDay(id),
          wasSent: isSent(application.stage),
        });
        if (draft.applied_on !== applied_on) rememberFilledDay(id, draft.applied_on);
        await saveWithUndo(application, draft, m.pipeline.moved(company, m.stages[stage]));
      },

      change: saveWithUndo,

      /** Adds a job to the pipeline, and returns the application's id if that worked. */
      track: async (job: Job, stage: "saved" | "applied"): Promise<number | undefined> => {
        try {
          const added = await api.addApplication(draftFromJob(job, stage));
          if (added.applied_on) rememberFilledDay(added.id, added.applied_on);
          showApplication(added);
          void applicationsChanged();
          const message =
            stage === "saved" ? m.jobs.savedToast(job.title) : m.jobs.appliedToast(job.title);
          notify.say(message, {
            label: m.common.undo,
            leavesForm: true,
            run: async () => {
              try {
                await saving.get(added.id);
                await api.deleteApplication(added.id, added.updated_at);
                forgetApplication(added.id);
                notify.say(m.common.undone);
              } catch (error) {
                notify.problem(
                  isConflict(error)
                    ? m.application.keptSinceAdded(added.company)
                    : messageOf(error),
                );
              }
              void applicationsChanged();
            },
          });
          return added.id;
        } catch (error) {
          notify.problem(messageOf(error));
          // A job can have one application. Another tab may have added it, so show that one.
          if (isConflict(error)) void applicationsChanged();
          return undefined;
        }
      },

      /** Only for jobs the user added. The text comes back with Undo. */
      removeJob: async (job: Job): Promise<void> => {
        try {
          await api.removeJob(job);
          navigate("jobs");
          await invalidate("jobs");
          notify.say(m.jobs.removedToast(job.title), {
            label: m.common.undo,
            leavesForm: true,
            run: async () => {
              try {
                const { title, company, location, url, description: text } = job;
                const again = { title, company, location, url, text, must_be_new: true };
                const { job: back } = await api.addJob(again);
                await invalidate("jobs");
                navigate("jobs", { job: back.id });
              } catch (error) {
                notify.problem(messageOf(error));
              }
            },
          });
        } catch (error) {
          notify.problem(messageOf(error));
          if (isConflict(error)) await invalidate("jobs");
        }
      },

      setHidden: async (job: Job, hidden: boolean): Promise<void> => {
        const set = async (value: boolean) => {
          await api.setHidden(job.id, value);
          void invalidate("jobs");
        };
        try {
          await set(hidden);
          if (!hidden) return;
          notify.say(m.jobs.hiddenToast(job.title), {
            label: m.common.undo,
            run: async () => {
              try {
                await set(false);
                notify.say(m.common.undone);
              } catch (error) {
                notify.problem(messageOf(error));
              }
            },
          });
        } catch (error) {
          notify.problem(messageOf(error));
        }
      },
    };
  }, [notify]);
}
