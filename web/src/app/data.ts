import { useCallback, useMemo } from "react";
import { ApiError, api, messageOf } from "../api/client.ts";
import { invalidate, peekResource, setResource, useResource } from "../api/store.ts";
import type { Application, ApplicationDraft, Job, Stage } from "../api/types.ts";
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

/** Everything that depends on an application. */
export function applicationsChanged(): Promise<void> {
  return invalidate("applications", "overview", "history", "jobs", "people", "cvs");
}

/** The fields of `before` that `after` changed. */
function changedFields(before: ApplicationDraft, after: ApplicationDraft) {
  const keys = Object.keys(before) as (keyof ApplicationDraft)[];
  return Object.fromEntries(
    keys.filter((key) => before[key] !== after[key]).map((key) => [key, before[key]]),
  ) as Partial<ApplicationDraft>;
}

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
    const save = async (application: Application, draft: ApplicationDraft): Promise<boolean> => {
      showUpdated({ ...application, ...draft });
      try {
        showUpdated(await api.updateApplication(application.id, draft));
        void applicationsChanged();
        return true;
      } catch (error) {
        showUpdated(application);
        notify.problem(messageOf(error));
        return false;
      }
    };

    const saveWithUndo = async (
      application: Application,
      draft: ApplicationDraft,
      message: string,
    ): Promise<boolean> => {
      const saved = await save(application, draft);
      if (saved) {
        notify.say(message, {
          label: m.common.undo,
          run: async () => {
            // Other fields may have changed since, such as new notes. Those stay.
            const all = peekResource<Application[]>("applications");
            const now = all?.find((each) => each.id === application.id);
            if (!now) return;
            const back = { ...draftOf(now), ...changedFields(draftOf(application), draft) };
            if (await save(now, back)) notify.say(m.common.undone);
          },
        });
      }
      return saved;
    };

    return {
      move: (application: Application, stage: Stage) =>
        application.stage === stage
          ? Promise.resolve(true)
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
                await api.deleteApplication(added.id);
                await applicationsChanged();
                notify.say(m.common.undone);
              } catch (error) {
                notify.problem(messageOf(error));
              }
            },
          });
          return added.id;
        } catch (error) {
          notify.problem(messageOf(error));
          // A job can have one application. Another tab may have added it, so show that one.
          if (error instanceof ApiError && error.status === 409) void applicationsChanged();
          return undefined;
        }
      },

      /** Only for jobs the user added. The text comes back with Undo. */
      removeJob: async (job: Job): Promise<void> => {
        try {
          await api.removeJob(job.id);
          navigate("jobs");
          await invalidate("jobs");
          notify.say(m.jobs.removedToast(job.title), {
            label: m.common.undo,
            run: async () => {
              try {
                const { title, company, location, url, description: text } = job;
                const { job: back } = await api.addJob({ title, company, location, url, text });
                await invalidate("jobs");
                navigate("jobs", { job: back.id });
              } catch (error) {
                notify.problem(messageOf(error));
              }
            },
          });
        } catch (error) {
          notify.problem(messageOf(error));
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
