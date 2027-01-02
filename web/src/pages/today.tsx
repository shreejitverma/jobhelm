import { useState } from "react";
import { api, jobQueryString, messageOf } from "../api/client.ts";
import { invalidate, useResource } from "../api/store.ts";
import type {
  Application,
  FollowUp,
  Job,
  Overview,
  StaleApplication,
  Suggestion,
} from "../api/types.ts";
import { BoardsAge, FailingBoards, failing, OldBoards } from "../app/boards.tsx";
import {
  boardsCheck,
  mailCheck,
  useApplicationId,
  useApplications,
  useBoards,
  useMail,
  useOverview,
  useSuggestions,
  useTracker,
} from "../app/data.ts";
import { describe, senderOf } from "../app/inbox-text.ts";
import { describeLookingFor, JobDate, JobFacts, queryFor } from "../app/jobs.tsx";
import { usePanels } from "../app/panels.tsx";
import { RefreshButton } from "../app/refresh.tsx";
import {
  addDays,
  daysFromToday,
  formatFullDay,
  formatNumber,
  formatRelativeDay,
  today,
} from "../lib/format.ts";
import { usePreferences } from "../lib/preferences.ts";
import { href } from "../lib/router.ts";
import { draftOf } from "../lib/stages.ts";
import { m } from "../messages.ts";
import { Button, LinkButton } from "../ui/button.tsx";
import { Icon } from "../ui/icons.tsx";
import {
  EmptyState,
  Facts,
  Loaded,
  Note,
  PageHeader,
  RowList,
  Section,
  StageTag,
} from "../ui/layout.tsx";
import { useNotify } from "../ui/toast.tsx";
import { MailCheckNote, MailFailures } from "./inbox.tsx";
import { pageAfter } from "./jobs.tsx";

const SHOWN = 4;
const NEW_JOBS_SHOWN = 6;
const NEW_JOBS_ASKED = 50;

export function TodayPage() {
  const overview = useOverview();
  const suggestions = useSuggestions();
  const mail = useMail();
  const boards = useBoards();
  const waiting = suggestions.data ?? [];
  const isKnown = (state: string | undefined) => state === "none" || state === "read";
  const mailState = mail.data && mailCheck(mail.data).state;
  const mailUnread = mailState !== undefined && !isKnown(mailState);
  const boardsKnown = isKnown(boards.data && boardsCheck(boards.data).state);
  const needs =
    overview.data && suggestions.data && (mail.data || mail.error !== undefined)
      ? waiting.length +
        overview.data.due.length +
        overview.data.follow_ups.length +
        overview.data.stale.length
      : undefined;

  return (
    <>
      <PageHeader
        eyebrow={formatFullDay(today())}
        title={m.pages.today}
        intro={
          needs !== undefined && (
            <>
              <strong className="font-semibold text-foreground">
                {needs === 0 && mailUnread ? m.today.mailUnread : m.today.summary(needs)}
              </strong>{" "}
              {needs > 0 && m.today.summaryHint}
              {needs === 0 && isKnown(mailState) && boardsKnown && m.today.allClear}
            </>
          )
        }
        actions={<RefreshButton />}
      />
      <div className="grid grid-cols-1 gap-x-10 gap-y-10 lg:grid-cols-[minmax(0,7fr)_minmax(0,5fr)]">
        <div className="space-y-10">
          {mail.data && mail.data.failures.length > 0 && <MailFailures mail={mail.data} />}
          {mail.data && mailUnread && <MailCheckNote mail={mail.data} />}
          <Loaded resource={suggestions} rows={2}>
            {(all) => (all.length > 0 ? <Emails suggestions={all} /> : null)}
          </Loaded>
          <Loaded resource={overview} rows={3}>
            {(data) => (
              <>
                {data.due.length > 0 && <Due applications={data.due} />}
                {data.follow_ups.length > 0 && <FollowUps asked={data.follow_ups} />}
                {data.stale.length > 0 && <Stale quiet={data.stale} />}
                <Counts overview={data} />
              </>
            )}
          </Loaded>
        </div>
        <NewJobs />
      </div>
    </>
  );
}

function Counts({ overview }: { overview: Overview }) {
  const at = (stage: string) => overview.stages.find((each) => each.stage === stage)?.count ?? 0;
  const open = at("applied") + at("assessment") + at("interview") + at("offer");
  const tiles = [
    { label: m.today.activeLabel, value: open },
    { label: m.today.interviewsLabel, value: at("interview") },
    { label: m.today.offersLabel, value: at("offer") },
  ];
  return (
    <dl className="grid grid-cols-3 divide-x rounded-card border bg-card">
      {tiles.map((tile) => (
        <div key={tile.label} className="flex flex-col-reverse justify-end px-4 py-4 sm:px-5">
          <dt className="mt-1 text-[0.8125rem] leading-snug text-muted-foreground">{tile.label}</dt>
          <dd className="font-mono text-2xl font-bold tracking-tight">
            {formatNumber(tile.value)}
          </dd>
        </div>
      ))}
    </dl>
  );
}

function Emails({ suggestions }: { suggestions: Suggestion[] }) {
  const applications = useApplications();
  const shown = suggestions.slice(0, SHOWN);
  const rest = suggestions.length - shown.length;
  return (
    <Section
      title={m.today.emailsTitle}
      count={formatNumber(suggestions.length)}
      hint={m.today.emailsHint}
      actions={
        <LinkButton size="small" href={href("inbox")}>
          {m.today.reviewAll}
        </LinkButton>
      }
    >
      <RowList label={m.today.emailsTitle}>
        {shown.map((suggestion) => (
          <li key={suggestion.id}>
            <a
              href={href("inbox", { email: suggestion.id })}
              className="flex items-start gap-4 px-4 py-4 transition-colors hover:bg-muted sm:px-5"
            >
              <Icon name="mail" className="mt-0.5 size-5 text-accent" />
              <span className="min-w-0 flex-1">
                <span className="block font-semibold">{m.signals[suggestion.reply.signal]}</span>
                <span className="mt-0.5 block text-sm text-muted-foreground">
                  {applications.data
                    ? describe(
                        suggestion,
                        applications.data.find((each) => each.id === suggestion.application_id),
                      )
                    : suggestion.reply.subject}
                </span>
                <span className="label-mono mt-2 block">
                  {senderOf(suggestion)}, {formatRelativeDay(suggestion.reply.received_at)}
                </span>
              </span>
            </a>
          </li>
        ))}
      </RowList>
      {rest > 0 && <p className="mt-3 text-sm text-muted-foreground">{m.today.moreEmails(rest)}</p>}
    </Section>
  );
}

/** One application in a list, with a button that opens it and room for one action. */
function ApplicationRow({
  application,
  lead,
  note,
  noteTone = "",
  action,
}: {
  application: Application;
  lead: string;
  note: string;
  noteTone?: string;
  action: React.ReactNode;
}) {
  const { openApplication } = usePanels();
  return (
    <li className="flex flex-wrap items-center gap-x-4 gap-y-3 px-4 py-4 sm:px-5">
      <div className="min-w-0 flex-1 basis-52">
        <button
          type="button"
          onClick={() => openApplication(application.id)}
          className="max-w-full text-left font-semibold underline-offset-4 hover:text-accent hover:underline"
        >
          {lead}
        </button>
        <Facts
          className="mt-0.5"
          items={[
            lead === application.company ? application.role : application.company,
            <StageTag key="stage" stage={application.stage} />,
          ]}
        />
        <p className={`label-mono mt-2 ${noteTone}`}>{note}</p>
      </div>
      {action}
    </li>
  );
}

function Due({ applications }: { applications: Application[] }) {
  const tracker = useTracker();
  return (
    <Section title={m.today.dueTitle} count={formatNumber(applications.length)}>
      <RowList label={m.today.dueTitle}>
        {applications.map((application) => {
          const date = application.next_action_on;
          const late = date !== null && daysFromToday(date) < 0;
          return (
            <ApplicationRow
              key={application.id}
              application={application}
              lead={application.next_action}
              note={late ? m.today.overdue(formatRelativeDay(date)) : m.today.dueToday}
              noteTone={late ? "text-warn!" : ""}
              action={
                <Button
                  size="small"
                  icon="check"
                  aria-label={m.today.dueDoneLabel(application.next_action)}
                  onClick={() =>
                    void tracker.change(
                      application,
                      { ...draftOf(application), next_action: "", next_action_on: null },
                      m.today.doneToast(application.next_action),
                    )
                  }
                >
                  {m.today.dueDone}
                </Button>
              }
            />
          );
        })}
      </RowList>
    </Section>
  );
}

/** One gentle reminder about a referral. It is the user who decides and writes. */
function FollowUps({ asked }: { asked: FollowUp[] }) {
  const notify = useNotify();
  const { openApplication } = usePanels();
  const finish = async (each: FollowUp) => {
    try {
      await api.finishFollowUp(each.application_id, each.person_id);
      await invalidate("overview");
    } catch (error) {
      notify.problem(messageOf(error));
    }
  };
  return (
    <Section title={m.today.referralTitle} hint={m.today.referralHint}>
      <RowList label={m.today.referralTitle}>
        {asked.map((each) => (
          <li
            key={`${each.application_id}-${each.person_id}`}
            className="flex flex-wrap items-center gap-x-4 gap-y-3 px-4 py-4 sm:px-5"
          >
            <div className="min-w-0 flex-1 basis-52">
              <button
                type="button"
                onClick={() => openApplication(each.application_id)}
                className="text-left font-semibold underline-offset-4 hover:text-accent hover:underline"
              >
                {m.today.referralAsked(each.name, each.company)}
              </button>
              <p className="label-mono mt-2">{formatRelativeDay(each.asked_on)}</p>
            </div>
            <Button
              size="small"
              icon="check"
              aria-label={m.today.referralDoneLabel(each.name)}
              onClick={() => void finish(each)}
            >
              {m.today.referralDone}
            </Button>
          </li>
        ))}
      </RowList>
    </Section>
  );
}

function Stale({ quiet }: { quiet: StaleApplication[] }) {
  const tracker = useTracker();
  return (
    <Section title={m.today.staleTitle} count={formatNumber(quiet.length)} hint={m.today.staleHint}>
      <RowList label={m.today.staleTitle}>
        {quiet.map(({ application, quiet_days }) => (
          <ApplicationRow
            key={application.id}
            application={application}
            lead={application.company}
            note={m.today.staleSince(quiet_days)}
            action={
              <Button
                size="small"
                icon="calendar"
                onClick={() =>
                  void tracker.change(
                    application,
                    {
                      ...draftOf(application),
                      next_action: m.today.followUpAction,
                      next_action_on: addDays(today(), 1),
                    },
                    m.today.followUpToast(application.company),
                  )
                }
              >
                {m.today.planFollowUp}
              </Button>
            }
          />
        ))}
      </RowList>
    </Section>
  );
}

function NewJobs() {
  const { lookingFor } = usePreferences();
  const boards = useBoards();
  // Jobs already in the pipeline are not news, so ask for more than are shown and leave those out.
  const query = { ...queryFor(lookingFor), posted_within_days: 7, limit: NEW_JOBS_ASKED };
  const jobs = useResource(`jobs${jobQueryString(query)}`, () => api.jobs(query));
  const applicationId = useApplicationId();
  const fresh = jobs.data?.items.filter((job) => applicationId(job) === null) ?? [];
  const everySeen = jobs.data !== undefined && jobs.data.total <= NEW_JOBS_ASKED;
  const what = describeLookingFor(lookingFor);
  const jobsAddress = {
    text: lookingFor?.text,
    place: lookingFor?.place,
    levels: lookingFor?.levels.join(","),
    unstated: (lookingFor?.levels.length ?? 0) > 0,
    workplaces: lookingFor?.workplaces.join(","),
    posted: 7,
  };
  const allJobs = href("jobs", jobsAddress);

  return (
    <Section
      title={m.today.newJobsTitle}
      count={everySeen ? formatNumber(fresh.length) : undefined}
      hint={
        <>
          {what ? m.today.newJobsHint(what) : m.today.newJobsAll}.{" "}
          <a
            href={href("settings", { section: "looking" })}
            className="text-accent underline underline-offset-4"
          >
            {m.today.changeLookingFor}
          </a>
        </>
      }
    >
      <Loaded resource={jobs} rows={4}>
        {(page) => {
          const elsewhere = page.elsewhere > 0 && (
            <p className="mt-3 flex flex-wrap items-center gap-x-3 gap-y-1 text-sm text-muted-foreground">
              {m.jobs.elsewhere(page.elsewhere)}
              <LinkButton
                size="small"
                href={href("jobs", {
                  ...jobsAddress,
                  elsewhere: true,
                  page: pageAfter(page.total),
                })}
              >
                {m.jobs.showMore}
              </LinkButton>
            </p>
          );
          if (fresh.length > 0) {
            return (
              <>
                {page.place_unknown && (
                  <div className="mb-4">
                    <Note tone="info">{m.jobs.placeUnknown(lookingFor?.place ?? "")}</Note>
                  </div>
                )}
                <BoardsAge boards={boards.data} />
                <RowList label={m.today.newJobsTitle}>
                  {fresh.slice(0, NEW_JOBS_SHOWN).map((job) => (
                    <NewJob
                      key={job.id}
                      job={job}
                      levelAsked={(lookingFor?.levels.length ?? 0) > 0}
                    />
                  ))}
                </RowList>
                <LinkButton look="quiet" size="small" className="mt-3" href={allJobs}>
                  {m.today.seeAllJobs}
                </LinkButton>
                {elsewhere}
              </>
            );
          }
          // Only boards that were read lately can say that there is nothing new.
          return (
            <Loaded resource={boards} rows={2}>
              {(all) => {
                const check = boardsCheck(all);
                if (check.state === "failed") return <FailingBoards boards={failing(all)} />;
                if (check.state === "old" || check.state === "unchecked") {
                  return <OldBoards boards={all} />;
                }
                if (page.items.length > 0) {
                  return (
                    <>
                      <p className="text-sm text-muted-foreground">{m.today.allTracked}</p>
                      {elsewhere}
                    </>
                  );
                }
                const none = check.state === "none";
                const [title, body] = none
                  ? [m.today.noBoardsTitle, m.today.noBoardsBody]
                  : [m.today.noNewJobs, m.today.noNewJobsBody];
                return (
                  <>
                    <EmptyState icon="jobs" title={title} body={body}>
                      <LinkButton
                        look={none ? "primary" : "secondary"}
                        href={href("settings", { section: "boards" })}
                      >
                        {m.today.addBoards}
                      </LinkButton>
                    </EmptyState>
                    {elsewhere}
                  </>
                );
              }}
            </Loaded>
          );
        }}
      </Loaded>
    </Section>
  );
}

function NewJob({ job, levelAsked }: { job: Job; levelAsked: boolean }) {
  const tracker = useTracker();
  const [busy, setBusy] = useState(false);
  const save = async () => {
    setBusy(true);
    await tracker.track(job, "saved");
    setBusy(false);
  };
  return (
    <li className="flex items-start gap-3 px-4 py-4 sm:px-5">
      <div className="min-w-0 flex-1">
        <a
          href={href("jobs", { text: job.title, job: job.id })}
          className="font-semibold underline-offset-4 hover:text-accent hover:underline"
        >
          {job.title}
        </a>
        <p className="text-sm">{job.company}</p>
        <JobFacts job={job} levelAsked={levelAsked} />
        <JobDate job={job} />
      </div>
      <Button
        size="small"
        icon="bookmark"
        busy={busy}
        aria-label={m.jobs.saveLabel(job.title)}
        onClick={() => void save()}
      >
        {m.jobs.save}
      </Button>
    </li>
  );
}
