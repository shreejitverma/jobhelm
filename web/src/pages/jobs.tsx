import { useEffect, useRef, useState } from "react";
import { api, jobQueryString, messageOf } from "../api/client.ts";
import { useResource } from "../api/store.ts";
import type { BoardStatus, Job, JobQuery, Level, Page, Workplace } from "../api/types.ts";
import { FailingBoards, failing } from "../app/boards.tsx";
import { useApplicationId, useBoards, useJob, useTracker } from "../app/data.ts";
import { JobDate, JobFacts, JobState, jobDate } from "../app/jobs.tsx";
import { usePanels } from "../app/panels.tsx";
import { RefreshButton } from "../app/refresh.tsx";
import { href, navigate, useRoute } from "../lib/router.ts";
import { m } from "../messages.ts";
import { Button, ExternalLink, LinkButton } from "../ui/button.tsx";
import { Checkbox, ChipGroup, SelectField } from "../ui/form.tsx";
import { Icon } from "../ui/icons.tsx";
import { EmptyState, Loaded, Note, PageHeader, PlainText, Skeleton } from "../ui/layout.tsx";

const PAGE_SIZE = 25;
const TYPING_PAUSE_MS = 250;
const LEVELS = Object.keys(m.levels) as Level[];
const WORKPLACES = Object.keys(m.workplaces) as Workplace[];
const POSTED = ["any", "1", "7", "14", "30"] as const;

export type JobFilters = {
  text: string;
  levels: Level[];
  workplaces: Workplace[];
  posted: (typeof POSTED)[number];
  closed: boolean;
  hidden: boolean;
  page: number;
};

/** Filters live in the address, so Back works and a search can be bookmarked. */
export function readFilters(params: URLSearchParams): JobFilters {
  const among = <T extends string>(name: string, allowed: readonly T[]) => {
    const asked = (params.get(name) ?? "").split(",");
    return allowed.filter((value) => asked.includes(value));
  };
  const posted = POSTED.find((value) => value === params.get("posted")) ?? "any";
  return {
    text: params.get("text") ?? "",
    levels: among("levels", LEVELS),
    workplaces: among("workplaces", WORKPLACES),
    posted,
    closed: params.get("closed") === "true",
    hidden: params.get("hidden") === "true",
    page: Math.max(1, Math.floor(Number(params.get("page")) || 1)),
  };
}

export function queryOf(filters: JobFilters): Partial<JobQuery> {
  return {
    text: filters.text,
    levels: filters.levels,
    workplaces: filters.workplaces,
    posted_within_days: filters.posted === "any" ? null : Number(filters.posted),
    include_closed: filters.closed,
    include_hidden: filters.hidden,
    limit: PAGE_SIZE,
    offset: (filters.page - 1) * PAGE_SIZE,
  };
}

function addressOf(filters: JobFilters, job?: number | null) {
  return {
    text: filters.text,
    levels: filters.levels.join(","),
    workplaces: filters.workplaces.join(","),
    posted: filters.posted === "any" ? null : filters.posted,
    closed: filters.closed,
    hidden: filters.hidden,
    page: filters.page > 1 ? filters.page : null,
    job,
  };
}

export function JobsPage() {
  const { params } = useRoute();
  const filters = readFilters(params);
  const selectedId = Number(params.get("job")) || null;
  const query = queryOf(filters);
  const jobs = useResource(`jobs${jobQueryString(query)}`, () => api.jobs(query));
  const boards = useBoards();

  // Keep the last list on screen while the next one loads, so typing does not make the page jump.
  const last = useRef<Page<Job>>(undefined);
  if (jobs.data) last.current = jobs.data;
  const shown = { ...jobs, data: jobs.data ?? (jobs.error ? undefined : last.current) };

  // Hiding the last job of a page leaves it empty. The page before it has the rest.
  const total = jobs.data?.total ?? 0;
  const lastPage = Math.max(1, Math.ceil(total / PAGE_SIZE));
  const isPastEnd = jobs.data?.items.length === 0 && total > 0 && filters.page > lastPage;
  // biome-ignore lint/correctness/useExhaustiveDependencies: the filters are in the address already
  useEffect(() => {
    if (isPastEnd) {
      navigate("jobs", addressOf({ ...filters, page: lastPage }, selectedId), true);
    }
  }, [isPastEnd, lastPage]);

  const active =
    filters.levels.length +
    filters.workplaces.length +
    (filters.posted === "any" ? 0 : 1) +
    (filters.closed ? 1 : 0) +
    (filters.hidden ? 1 : 0);

  const change = (next: Partial<JobFilters>) =>
    navigate("jobs", addressOf({ ...filters, page: 1, ...next }), true);
  const clear = () => navigate("jobs", {}, true);

  // The job in the address may be on another page of the list, or not in it at all: an application
  // can lead here after its job has closed. What the list knows is shown until the rest arrives.
  const opened = useJob(selectedId);
  const selected = opened.data ?? shown.data?.items.find((job) => job.id === selectedId);
  const beside = selectedId === null ? "" : "hidden lg:block";

  return (
    <>
      {selectedId !== null && <h1 className="sr-only lg:hidden">{m.pages.jobs}</h1>}
      <div className={beside}>
        <PageHeader title={m.pages.jobs} intro={m.jobs.intro} actions={<RefreshButton />} />
        <Filters filters={filters} active={active} onChange={change} onClear={clear} />
      </div>
      <Loaded resource={shown} rows={5}>
        {(page) => {
          const empty = page.items.length === 0;
          if (empty && page.total > 0) return <Skeleton rows={5} />;
          const list = empty ? (
            <NoJobs
              boards={boards.data}
              filtered={active > 0 || filters.text !== ""}
              onClear={clear}
            />
          ) : (
            <>
              <ul aria-label={m.jobs.listLabel} className="divide-y rounded-card border bg-card">
                {page.items.map((job) => (
                  <JobRow
                    key={job.id}
                    job={job}
                    current={job.id === selectedId}
                    address={href("jobs", addressOf(filters, job.id))}
                  />
                ))}
              </ul>
              <Pager filters={filters} total={page.total} />
            </>
          );
          if (empty && selectedId === null) return list;
          return (
            <>
              {!empty && (
                <p role="status" className={`label-mono mb-3 ${beside}`}>
                  {m.jobs.found(page.total)}
                </p>
              )}
              <div className="grid grid-cols-1 items-start gap-6 lg:grid-cols-[minmax(0,5fr)_minmax(0,7fr)]">
                <div className={beside}>{list}</div>
                {selectedId === null && (
                  <p className="sticky top-24 hidden rounded-card border border-dashed border-control/60 px-6 py-24 text-center text-sm text-muted-foreground lg:block">
                    {m.jobs.choose}
                  </p>
                )}
                {selected && (
                  <JobDetail
                    key={selected.id}
                    job={selected}
                    loading={opened.loading}
                    error={opened.error}
                    onRetry={opened.reload}
                    back={href("jobs", addressOf(filters))}
                  />
                )}
                {selectedId !== null && !selected && (
                  <Loaded resource={opened} rows={2}>
                    {() => null}
                  </Loaded>
                )}
              </div>
            </>
          );
        }}
      </Loaded>
    </>
  );
}

function NoJobs({
  boards,
  filtered,
  onClear,
}: {
  boards: BoardStatus[] | undefined;
  filtered: boolean;
  onClear: () => void;
}) {
  const failed = failing(boards);
  if (failed.length > 0) {
    return (
      <FailingBoards boards={failed}>
        {filtered && <Button onClick={onClear}>{m.jobs.clear}</Button>}
      </FailingBoards>
    );
  }
  return boards?.length !== 0 ? (
    <EmptyState icon="search" title={m.jobs.noneTitle} body={m.jobs.noneBody}>
      <Button onClick={onClear}>{m.jobs.clear}</Button>
    </EmptyState>
  ) : (
    <EmptyState icon="jobs" title={m.jobs.emptyTitle} body={m.jobs.emptyBody}>
      <LinkButton look="primary" href={href("settings", { section: "boards" })}>
        {m.jobs.chooseBoards}
      </LinkButton>
    </EmptyState>
  );
}

function Filters({
  filters,
  active,
  onChange,
  onClear,
}: {
  filters: JobFilters;
  active: number;
  onChange: (next: Partial<JobFilters>) => void;
  onClear: () => void;
}) {
  const [open, setOpen] = useState(false);
  return (
    <search className="mb-6 block">
      <div className="flex gap-3">
        <SearchBox text={filters.text} onSearch={(text) => onChange({ text })} />
        <Button
          icon="filter"
          aria-expanded={open}
          aria-controls="job-filters"
          onClick={() => setOpen(!open)}
          className={active > 0 ? "border-accent! text-accent" : ""}
        >
          {active > 0 ? m.jobs.filtersActive(active) : m.jobs.filters}
        </Button>
      </div>
      <div id="job-filters" hidden={!open} className="mt-3 rounded-card border bg-card p-5">
        <div className="flex flex-wrap gap-x-10 gap-y-5">
          <ChipGroup
            label={m.jobs.level}
            options={LEVELS.map((value) => ({ value, label: m.levels[value] }))}
            selected={filters.levels}
            onChange={(levels) => onChange({ levels })}
          />
          <ChipGroup
            label={m.jobs.workplace}
            options={WORKPLACES.map((value) => ({ value, label: m.workplaces[value] }))}
            selected={filters.workplaces}
            onChange={(workplaces) => onChange({ workplaces })}
          />
          <SelectField
            label={m.jobs.posted}
            className="w-44"
            value={filters.posted}
            onChange={(event) => onChange({ posted: event.target.value as JobFilters["posted"] })}
          >
            {POSTED.map((value) => (
              <option key={value} value={value}>
                {m.jobs.postedOptions[value]}
              </option>
            ))}
          </SelectField>
        </div>
        <div className="mt-4 flex flex-wrap items-center gap-x-6 gap-y-1 border-t pt-3">
          <Checkbox
            label={m.jobs.includeHidden}
            checked={filters.hidden}
            onChange={(hidden) => onChange({ hidden })}
          />
          <Checkbox
            label={m.jobs.includeClosed}
            checked={filters.closed}
            onChange={(closed) => onChange({ closed })}
          />
          {active > 0 && (
            <Button look="quiet" size="small" className="ml-auto" onClick={onClear}>
              {m.jobs.clear}
            </Button>
          )}
        </div>
      </div>
    </search>
  );
}

/** Searches after a short pause in typing, or at once on Enter. */
function SearchBox({ text, onSearch }: { text: string; onSearch: (text: string) => void }) {
  const [typed, setTyped] = useState(text);
  const sent = useRef(text);
  const search = useRef(onSearch);
  search.current = onSearch;

  // The address can change without typing, such as with Back or Clear filters.
  useEffect(() => {
    if (text !== sent.current) {
      sent.current = text;
      setTyped(text);
    }
  }, [text]);

  useEffect(() => {
    if (typed === sent.current) return;
    const timer = setTimeout(() => {
      sent.current = typed;
      search.current(typed);
    }, TYPING_PAUSE_MS);
    return () => clearTimeout(timer);
  }, [typed]);

  return (
    <form
      className="relative min-w-0 flex-1"
      onSubmit={(event) => {
        event.preventDefault();
        sent.current = typed;
        onSearch(typed);
      }}
    >
      <Icon
        name="search"
        className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground"
      />
      <input
        type="search"
        name="search"
        aria-label={m.jobs.search}
        placeholder={m.jobs.searchPlaceholder}
        value={typed}
        onChange={(event) => setTyped(event.target.value)}
        className="field pl-9!"
      />
    </form>
  );
}

function JobRow({ job, current, address }: { job: Job; current: boolean; address: string }) {
  return (
    <li
      className={`relative flex items-start gap-3 px-4 py-4 transition-colors first:rounded-t-card last:rounded-b-card hover:bg-muted sm:px-5 ${current ? "bg-muted shadow-[inset_2px_0_0_var(--accent)]" : ""}`}
    >
      <div className="min-w-0 flex-1">
        {/* The link covers the whole row, so a tap anywhere opens the job. */}
        <a
          href={address}
          aria-current={current ? "true" : undefined}
          className="font-semibold after:absolute after:inset-0 after:rounded-[inherit]"
        >
          {job.title}
        </a>
        <p className="text-sm">{job.company}</p>
        <JobFacts job={job} />
        <JobDate job={job} />
      </div>
      <JobState job={job} />
    </li>
  );
}

function Pager({ filters, total }: { filters: JobFilters; total: number }) {
  const pages = Math.ceil(total / PAGE_SIZE);
  if (pages < 2) return null;
  const go = (page: number) => {
    navigate("jobs", addressOf({ ...filters, page }));
    window.scrollTo(0, 0);
  };
  return (
    <nav aria-label={m.jobs.pagination} className="mt-4 flex items-center justify-between gap-4">
      <Button size="small" disabled={filters.page <= 1} onClick={() => go(filters.page - 1)}>
        {m.jobs.previous}
      </Button>
      <span className="label-mono">{m.jobs.pageOf(filters.page, pages)}</span>
      <Button size="small" disabled={filters.page >= pages} onClick={() => go(filters.page + 1)}>
        {m.jobs.next}
      </Button>
    </nav>
  );
}

/** The text of the job, why it is missing, or that it is on its way. */
function Description({
  job,
  loading,
  error,
  onRetry,
}: {
  job: Job;
  loading: boolean;
  error: unknown;
  onRetry: () => void;
}) {
  if (job.description) {
    return <PlainText text={job.description} className="max-w-prose text-[0.9375rem]" />;
  }
  if (loading) {
    return (
      <p role="status" className="text-muted-foreground">
        {m.jobs.loadingDescription}
      </p>
    );
  }
  const reason = error === undefined ? job.description_error : messageOf(error);
  if (reason) {
    return (
      <Note
        tone="warn"
        title={m.jobs.descriptionFailed}
        action={
          <Button size="small" icon="refresh" onClick={onRetry}>
            {m.common.retry}
          </Button>
        }
      >
        {reason}
      </Note>
    );
  }
  return <p className="text-muted-foreground">{m.jobs.noDescription}</p>;
}

function JobDetail({
  job,
  loading,
  error,
  onRetry,
  back,
}: {
  job: Job;
  /** True while the description may still arrive. */
  loading: boolean;
  /** Why the job could not be read on its own. */
  error: unknown;
  onRetry: () => void;
  back: string;
}) {
  const tracker = useTracker();
  const { openApplication } = usePanels();
  const heading = useRef<HTMLHeadingElement>(null);
  const applicationId = useApplicationId()(job);
  const [busy, setBusy] = useState(false);
  const run = async (change: Promise<void>) => {
    setBusy(true);
    await change;
    setBusy(false);
  };

  useEffect(() => {
    // On a phone the job replaces the list, so start at its top.
    if (!window.matchMedia("(min-width: 64rem)").matches) window.scrollTo(0, 0);
    heading.current?.focus({ preventScroll: true });
  }, []);

  return (
    <article
      aria-label={m.jobs.detailLabel}
      className="rounded-card lg:sticky lg:top-24 lg:max-h-[calc(100dvh-8rem)] lg:overflow-y-auto lg:border lg:bg-card lg:p-7"
    >
      <LinkButton
        look="quiet"
        size="small"
        icon="back"
        href={back}
        className="-ml-3 mb-4 lg:hidden"
      >
        {m.pages.jobs}
      </LinkButton>
      <h2 ref={heading} tabIndex={-1} className="text-2xl font-bold tracking-tight outline-none">
        {job.title}
      </h2>
      <p className="mt-1 text-lg">{job.company}</p>
      <div className="mt-2">
        <JobFacts job={job} />
      </div>
      <p className="label-mono mt-3">
        {jobDate(job)}.{!job.from_feed && ` ${m.jobs.from(job.service)}.`}
      </p>
      {job.from_feed && (
        <p className="mt-2 text-sm">
          <ExternalLink href={job.url}>{m.jobs.credit(job.service)}</ExternalLink>
        </p>
      )}
      {job.closed_at && (
        <div className="mt-5">
          <Note tone="warn" title={m.jobs.closed}>
            {m.jobs.closedHint}
          </Note>
        </div>
      )}
      <div className="mt-6 flex flex-wrap gap-3">
        {applicationId === null ? (
          <>
            <Button
              look="primary"
              icon="bookmark"
              disabled={busy}
              onClick={() => void run(tracker.track(job, "saved"))}
            >
              {m.jobs.save}
            </Button>
            <Button
              icon="send"
              disabled={busy}
              onClick={() => void run(tracker.track(job, "applied"))}
            >
              {m.jobs.applied}
            </Button>
          </>
        ) : (
          <Button look="primary" onClick={() => openApplication(applicationId)}>
            {m.jobs.viewApplication}
          </Button>
        )}
        <ExternalLink href={job.url} look="secondary">
          {m.jobs.openPosting}
        </ExternalLink>
        {applicationId === null && (
          <Button
            look="quiet"
            icon="hide"
            disabled={busy}
            aria-label={job.hidden ? undefined : m.jobs.hideLabel(job.title)}
            onClick={() => void run(tracker.setHidden(job, !job.hidden))}
          >
            {job.hidden ? m.jobs.unhide : m.jobs.hide}
          </Button>
        )}
      </div>
      <p className="mt-5">
        <a
          href={href("cv", { job: job.id, name: m.common.at(job.title, job.company) })}
          className="inline-flex items-center gap-2 text-sm font-medium text-accent underline-offset-4 hover:underline"
        >
          <Icon name="cv" />
          {m.jobs.checkCv}
        </a>
      </p>
      <div className="mt-7 border-t pt-6">
        <h3 className="mb-3 font-bold">{m.jobs.descriptionTitle}</h3>
        <Description job={job} loading={loading} error={error} onRetry={onRetry} />
      </div>
    </article>
  );
}
