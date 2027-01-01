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
import { draftFromJob, draftOf, withStage } from "../lib/stages.ts";
import { m } from "../messages.ts";
import { useNotify } from "../ui/toast.tsx";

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

/** "Nothing found" is only true of boards that were read. */
export const someUnread = (boards: BoardStatus[] | undefined): boolean =>
  !boards || boards.some((board) => board.error !== null || board.last_read === null);

/** True when every mailbox was read and nothing failed, so that no news means no news. */
export function isMailRead(mail: MailStatus): boolean {
  return mail.failures.length === 0 && mail.accounts.every((each) => each.last_sync !== null);
}

/** Everything that depends on an application. */
export function applicationsChanged(): Promise<void> {
  return invalidate("applications", "overview", "history", "jobs", "people", "cvs", "suggestions");
}

/** The fields that differ, as they are in `draft`. */
export function differences(draft: ApplicationDraft, other: ApplicationDraft) {
  const keys = Object.keys(draft) as (keyof ApplicationDraft)[];
  return Object.fromEntries(
    keys.filter((key) => draft[key] !== other[key]).map((key) => [key, draft[key]]),
  ) as Partial<ApplicationDraft>;
}

/** For each application that is being saved: how it is stored once that has ended. */
const saving = new Map<number, Promise<Application>>();

/** Changes to applications and jobs, each with its message and, where it can be, an Undo. */
export function useTracker() {
  const notify = useNotify();

  return useMemo(() => {
    const showUpdated = (updated: Application) => {
      const all = peekResource<Application[]>("applications");
      if (all) {
        setResource(
          "applications",
          all.map((each) => (each.id === updated.id ? updated : each)),
        );
      }
    };

    /** Saves the draft and shows it at once, and puts the old one back if the server refuses. */
    const save = async (
      application: Application,
      draft: ApplicationDraft,
    ): Promise<Application | undefined> => {
      const { id } = application;
      let stored = application;
      // A quick second change is made from the first, which the page shows before it is saved.
      const attempt = (saving.get(id) ?? Promise.resolve(application)).then((before) => {
        stored = before;
        return api.updateApplication(id, { ...draft, updated_at: before.updated_at });
      });
      const ended = attempt.catch(() => stored);
      saving.set(id, ended);
      showUpdated({ ...application, ...draft });
      const isLast = () => saving.get(id) === ended;
      try {
        const saved = await attempt;
        if (isLast()) {
          showUpdated(saved);
          void applicationsChanged();
        }
        return saved;
      } catch (error) {
        if (isLast()) showUpdated(stored);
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
        if (await save(now, { ...draftOf(now), ...replaced })) notify.say(m.common.undone);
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
      move: (application: Application, stage: Stage) =>
        application.stage === stage
          ? Promise.resolve()
          : saveWithUndo(
              application,
              withStage(draftOf(application), stage),
              m.pipeline.moved(application.company, m.stages[stage]),
            ),

      change: saveWithUndo,

      /** Adds a job to the pipeline, and returns the application's id if that worked. */
      track: async (job: Job, stage: "saved" | "applied"): Promise<number | undefined> => {
        try {
          const added = await api.addApplication(draftFromJob(job, stage));
          await applicationsChanged();
          const message =
            stage === "saved" ? m.jobs.savedToast(job.title) : m.jobs.appliedToast(job.title);
          notify.say(message, {
            label: m.common.undo,
            run: async () => {
              try {
                await saving.get(added.id);
                await api.deleteApplication(added.id, added.updated_at);
                notify.say(m.common.undone);
              } catch (error) {
                notify.problem(
                  isConflict(error)
                    ? m.application.keptSinceAdded(added.company)
                    : messageOf(error),
                );
              }
              await applicationsChanged();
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
          await invalidate("jobs");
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
