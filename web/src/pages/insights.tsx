import { useState } from "react";
import type { Overview, SourceInsight, StageCount, WeekCount } from "../api/types.ts";
import { useOverview } from "../app/data.ts";
import { formatDate, formatNumber, formatPercent } from "../lib/format.ts";
import { href } from "../lib/router.ts";
import { m } from "../messages.ts";
import { Button, LinkButton } from "../ui/button.tsx";
import { Card, EmptyState, Loaded, Note, PageHeader, StageTag } from "../ui/layout.tsx";

export function InsightsPage() {
  const overview = useOverview();
  return (
    <>
      <PageHeader title={m.pages.insights} intro={m.insights.intro} />
      <Loaded resource={overview} rows={4}>
        {(data) =>
          sentCount(data) === 0 ? (
            <EmptyState icon="insights" title={m.insights.emptyTitle} body={m.insights.emptyBody}>
              <LinkButton look="primary" href={href("pipeline")}>
                {m.insights.goToPipeline}
              </LinkButton>
            </EmptyState>
          ) : (
            <div className="space-y-6">
              <Rates overview={data} />
              {data.rates.left_out > 0 && (
                <Note tone="info">
                  {m.insights.leftOut(data.rates.left_out)}
                  {data.rates.response_left_out > 0 &&
                    ` ${m.insights.heardLeftOut(data.rates.response_left_out)}`}
                </Note>
              )}
              <div className="grid grid-cols-1 items-start gap-6 lg:grid-cols-2">
                <Funnel funnel={data.funnel} hasShares={data.rates.left_out === 0} />
                <Weekly weeks={data.weeks} undated={data.undated} />
              </div>
              {data.sources.counts.length > 0 && <Sources sources={data.sources} />}
              <Now stages={data.stages} />
            </div>
          )
        }
      </Loaded>
    </>
  );
}

const sentCount = (overview: Overview) =>
  overview.funnel.find((step) => step.stage === "applied")?.count ?? 0;

function Rates({ overview }: { overview: Overview }) {
  const { response, interview, offer, left_out, response_left_out } = overview.rates;
  const rate = (value: number | null, leftOut: number) => {
    if (value !== null) return formatPercent(value);
    return leftOut > 0 ? m.insights.rateUnknown : m.insights.noRate;
  };
  const ofKnown = left_out > 0 ? m.insights.ofKnown : m.insights.ofSent;
  const tiles = [
    {
      label: m.insights.sent,
      value: formatNumber(sentCount(overview)),
      note: m.insights.sentSoFar,
    },
    {
      label: m.insights.responseRate,
      value: rate(response, response_left_out),
      note: response_left_out > 0 ? m.insights.ofAnswered : m.insights.ofSent,
    },
    {
      label: m.insights.interviewRate,
      value: rate(interview, left_out),
      note: ofKnown,
    },
    { label: m.insights.offerRate, value: rate(offer, left_out), note: ofKnown },
  ];
  return (
    <dl className="grid grid-cols-2 gap-3 sm:gap-4 lg:grid-cols-4">
      {tiles.map((tile) => (
        <div key={tile.label} className="flex flex-col rounded-card border bg-card p-5">
          <dt className="order-2 mt-1 text-sm font-medium">{tile.label}</dt>
          <dd className="order-1 font-mono text-3xl font-bold tracking-tight sm:text-4xl">
            {tile.value}
          </dd>
          <dd className="order-3 mt-0.5 text-[0.8125rem] text-muted-foreground">{tile.note}</dd>
        </div>
      ))}
    </dl>
  );
}

/** Says which ways of finding jobs work, and no more than the numbers allow. */
function Sources({ sources }: { sources: SourceInsight }) {
  const { verdict } = sources;
  const says =
    verdict.kind === "not_enough"
      ? m.insights.sourcesNotEnough(verdict.needed)
      : verdict.kind === "clear"
        ? m.insights.sourcesClear(m.foundThrough[verdict.best])
        : m.insights.sourcesSame;
  return (
    <Card>
      <h2 className="text-lg font-bold tracking-tight">{m.insights.sourcesTitle}</h2>
      <p className="mt-1 mb-5 max-w-prose text-sm">{says}</p>
      <table className="w-full text-sm">
        <caption className="sr-only">{m.insights.sourcesTitle}</caption>
        <thead>
          <tr className="text-left text-muted-foreground">
            <th scope="col" className="py-2 pr-4 font-medium">
              {m.insights.sourcesWay}
            </th>
            <th scope="col" className="py-2 pr-4 text-right font-medium">
              {m.insights.sourcesApplications}
            </th>
            <th scope="col" className="py-2 text-right font-medium">
              {m.insights.sourcesInterviews}
            </th>
          </tr>
        </thead>
        <tbody className="divide-y border-t">
          {sources.counts.map((count) => (
            <tr key={count.found_through}>
              <th scope="row" className="py-2.5 pr-4 text-left font-medium">
                {m.foundThrough[count.found_through]}
              </th>
              <td className="py-2.5 pr-4 text-right font-mono">
                {formatNumber(count.applications)}
              </td>
              <td className="py-2.5 text-right font-mono">
                {count.interviews === null ? (
                  <span className="font-sans text-muted-foreground">{m.insights.tooFew}</span>
                ) : (
                  formatNumber(count.interviews)
                )}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      <p className="mt-4 text-[0.8125rem] leading-relaxed text-muted-foreground">
        {m.insights.sourcesNote}
        {sources.left_out > 0 && ` ${m.insights.sourcesLeftOut(sources.left_out)}`}
      </p>
    </Card>
  );
}

/**
 * Every bar carries its own number, and the whole thing is a real table underneath. Without
 * `hasShares`, some applications may have got further than is known, so only Applied has a share.
 */
function Funnel({ funnel, hasShares }: { funnel: StageCount[]; hasShares: boolean }) {
  const sent = Math.max(1, funnel.find((step) => step.stage === "applied")?.count ?? 1);
  // Saved jobs were never sent, so they have no share of what was sent.
  const steps = funnel.filter((step) => step.stage !== "saved");
  return (
    <Card>
      <h2 className="text-lg font-bold tracking-tight">{m.insights.funnelTitle}</h2>
      <p className="mt-1 mb-6 text-sm text-muted-foreground">{m.insights.funnelHint}</p>
      <table className="w-full text-sm">
        <caption className="sr-only">{m.insights.funnelCaption}</caption>
        <thead className="sr-only">
          <tr>
            <th scope="col">{m.insights.stage}</th>
            <th scope="col">{m.insights.applications}</th>
            <th scope="col">{m.insights.share}</th>
          </tr>
        </thead>
        <tbody>
          {steps.map((step) => (
            <tr key={step.stage}>
              <th scope="row" className="w-28 py-2.5 pr-3 text-left font-medium">
                {m.stages[step.stage]}
              </th>
              <td className="py-2.5">
                <span className="flex items-center gap-2.5">
                  <span
                    aria-hidden="true"
                    className="h-5 rounded-r bg-chart-1"
                    // The widest bar leaves room for its number.
                    style={{ width: `${(step.count / sent) * 84}%` }}
                  />
                  <span className="font-mono font-bold">{formatNumber(step.count)}</span>
                </span>
              </td>
              <td className="w-12 py-2.5 text-right font-mono text-muted-foreground">
                {(hasShares || step.stage === "applied") && formatPercent(step.count / sent)}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </Card>
  );
}

function Weekly({ weeks, undated }: { weeks: WeekCount[]; undated: number }) {
  const [table, setTable] = useState(false);
  const counts = weeks.map((week) => week.applied);
  const sent = counts.reduce((sum, count) => sum + count, 0);
  return (
    <Card>
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h2 className="text-lg font-bold tracking-tight">{m.insights.weeklyTitle}</h2>
          <p className="mt-1 text-sm text-muted-foreground">{m.insights.weeklyHint}</p>
        </div>
        <Button size="small" onClick={() => setTable(!table)}>
          {table ? m.insights.showChart : m.insights.showTable}
        </Button>
      </div>
      <p className="mt-4 mb-6 text-sm">
        {m.insights.weeklySummary(sent, weeks.length, Math.max(0, ...counts))}
        {undated > 0 && ` ${m.insights.undated(undated)}`}
      </p>
      {table ? <WeeklyTable weeks={weeks} /> : <WeeklyChart weeks={weeks} />}
    </Card>
  );
}

/** A round top for the axis, and a whole-number middle: 4, 10, 20, 50... */
export function axisTop(highest: number): number {
  for (let size = 1; ; size *= 10) {
    for (const step of [4, 10, 20]) {
      if (highest <= step * size) return step * size;
    }
  }
}

/** The sentence above and the table carry the same numbers, so the drawing is hidden from readers. */
function WeeklyChart({ weeks }: { weeks: WeekCount[] }) {
  const top = axisTop(Math.max(...weeks.map((week) => week.applied), 1));
  return (
    <div aria-hidden="true">
      <div className="flex gap-2">
        <div className="label-mono flex h-44 flex-col justify-between text-right">
          {[top, top / 2, 0].map((tick) => (
            <span key={tick} className="-my-2">
              {formatNumber(tick)}
            </span>
          ))}
        </div>
        <div className="relative h-44 min-w-0 flex-1">
          <div className="absolute inset-0 flex flex-col justify-between">
            <span className="h-px bg-border" />
            <span className="h-px bg-border" />
            <span className="h-px bg-control" />
          </div>
          <div className="relative flex h-full">
            {weeks.map((week, index) => (
              <div
                key={week.starts_on}
                className="group relative flex min-w-0 flex-1 items-end justify-center px-1 hover:bg-muted/60"
              >
                <span
                  className="w-full max-w-6 rounded-t bg-chart-1"
                  style={{ height: `${(week.applied / top) * 100}%` }}
                />
                <div
                  className={`pointer-events-none absolute bottom-full z-10 mb-1 hidden rounded-card border border-control/60 bg-card px-3 py-2 text-[0.8125rem] whitespace-nowrap shadow-lg shadow-black/30 group-hover:block ${index < weeks.length / 2 ? "left-0" : "right-0"}`}
                >
                  <p>
                    <strong>{formatNumber(week.applied)}</strong>{" "}
                    <span className="text-muted-foreground">{m.insights.applied}</span>
                  </p>
                  <p className="label-mono mt-1">
                    {m.insights.week} {formatDate(week.starts_on)}
                  </p>
                </div>
              </div>
            ))}
          </div>
        </div>
      </div>
      <div className="label-mono mt-2 flex pl-5">
        {weeks.map((week, index) => (
          <span
            key={week.starts_on}
            className="flex min-w-0 flex-1 justify-center whitespace-nowrap"
          >
            {index % 3 === 1 && formatDate(week.starts_on)}
          </span>
        ))}
      </div>
    </div>
  );
}

function WeeklyTable({ weeks }: { weeks: WeekCount[] }) {
  return (
    <table className="w-full text-left text-sm">
      <caption className="sr-only">{m.insights.weeklyCaption}</caption>
      <thead className="border-b text-muted-foreground">
        <tr>
          <th scope="col" className="py-2 font-medium">
            {m.insights.week}
          </th>
          <th scope="col" className="py-2 text-right font-medium">
            {m.insights.applied}
          </th>
        </tr>
      </thead>
      <tbody className="divide-y">
        {[...weeks].reverse().map((week) => (
          <tr key={week.starts_on}>
            <th scope="row" className="py-1.5 font-normal">
              {formatDate(week.starts_on)}
            </th>
            <td className="py-1.5 text-right font-mono">{formatNumber(week.applied)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function Now({ stages }: { stages: StageCount[] }) {
  return (
    <Card>
      <h2 className="mb-4 text-lg font-bold tracking-tight">{m.insights.nowTitle}</h2>
      <dl className="grid grid-cols-2 gap-x-6 gap-y-3 sm:grid-cols-4">
        {stages.map(({ stage, count }) => (
          <div key={stage} className="flex items-baseline justify-between gap-3 border-b pb-2">
            <dt>
              <StageTag stage={stage} />
            </dt>
            <dd className="font-mono font-bold">{formatNumber(count)}</dd>
          </div>
        ))}
      </dl>
    </Card>
  );
}
