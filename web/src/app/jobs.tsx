import type { Job, JobQuery } from "../api/types.ts";
import { formatList, formatRelativeDay } from "../lib/format.ts";
import type { LookingFor } from "../lib/preferences.ts";
import { m } from "../messages.ts";
import { Facts, StageTag, Tag } from "../ui/layout.tsx";
import { useApplications } from "./data.ts";

const SOURCES: Record<string, string> = {
  greenhouse: "Greenhouse",
  lever: "Lever",
  ashby: "Ashby",
  workable: "Workable",
  smartrecruiters: "SmartRecruiters",
  recruitee: "Recruitee",
  remotive: "Remotive",
  arbeitnow: "Arbeitnow",
  themuse: "The Muse",
};

/** The board's public name. Some boards ask for this credit beside each job. */
export function sourceName(job: Job): string {
  const kind = job.source.split(":", 1)[0] ?? job.source;
  return SOURCES[kind] ?? kind;
}

export function JobFacts({ job }: { job: Job }) {
  return (
    <Facts
      items={[
        job.location,
        job.workplace && m.workplaces[job.workplace],
        job.level && m.levels[job.level],
      ]}
    />
  );
}

/** When it was posted, or when JobHelm first saw it if the board does not say. */
export function jobDate(job: Job): string {
  return job.posted_on
    ? m.jobs.postedOn(formatRelativeDay(job.posted_on))
    : m.jobs.firstSeen(formatRelativeDay(job.first_seen));
}

/** What the user has done with a job, if anything. */
export function JobState({ job }: { job: Job }) {
  const applications = useApplications();
  const application = applications.data?.find((each) => each.id === job.application_id);
  if (application) return <StageTag stage={application.stage} />;
  if (job.closed_at) return <Tag>{m.jobs.closed}</Tag>;
  if (job.hidden) return <Tag>{m.jobs.hiddenBadge}</Tag>;
  return null;
}

export function queryFor(lookingFor: LookingFor | null): Partial<JobQuery> {
  return lookingFor
    ? {
        text: lookingFor.text,
        levels: lookingFor.levels,
        workplaces: lookingFor.workplaces,
      }
    : {};
}

/** The same choice in words: "nurse, Remote". */
export function describeLookingFor(lookingFor: LookingFor | null): string {
  if (!lookingFor) return "";
  return formatList(
    [
      lookingFor.text.trim(),
      ...lookingFor.levels.map((level) => m.levels[level]),
      ...lookingFor.workplaces.map((workplace) => m.workplaces[workplace]),
    ].filter(Boolean),
  );
}
