import type { JobSearch } from "../api/client.ts";
import type { Job } from "../api/types.ts";
import { daysFromToday, formatList, formatRelativeDay } from "../lib/format.ts";
import type { LookingFor } from "../lib/preferences.ts";
import { m } from "../messages.ts";
import { Facts, StageTag, Tag } from "../ui/layout.tsx";
import { useApplications } from "./data.ts";

export function JobFacts({ job }: { job: Job }) {
  return (
    <Facts
      items={[
        job.location,
        job.location_unclear && m.jobs.locationUnclear,
        job.workplace && m.workplaces[job.workplace],
        job.level && m.levels[job.level],
        job.pay && <span className="text-foreground">{job.pay}</span>,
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

/** Days since it went up, or since JobHelm first saw it. */
export function daysUp(job: Job): number {
  return -daysFromToday(job.posted_on ?? job.first_seen);
}

/** Names the feed a job comes from. The feeds ask for that credit wherever their jobs are shown. */
export function JobDate({ job }: { job: Job }) {
  return (
    <p className="label-mono mt-2">
      {jobDate(job)}
      {job.from_feed && <>, {m.jobs.via(job.service)}</>}
    </p>
  );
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

export function queryFor(lookingFor: LookingFor | null): Partial<JobSearch> {
  return lookingFor
    ? {
        text: lookingFor.text,
        place: lookingFor.place,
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
      lookingFor.place.trim(),
      ...lookingFor.levels.map((level) => m.levels[level]),
      ...lookingFor.workplaces.map((workplace) => m.workplaces[workplace]),
    ].filter(Boolean),
  );
}
