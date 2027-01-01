import { useId, useState } from "react";
import { api } from "../api/client.ts";
import { useResource } from "../api/store.ts";
import type { CvFinding, CvReview, CvSeverity, JobChoice, SavedCv } from "../api/types.ts";
import { AiHelp } from "../app/ai-help.tsx";
import { useApplications, useCv } from "../app/data.ts";
import { ReplaceCv, UploadArea } from "../app/upload.tsx";
import { formatNumber } from "../lib/format.ts";
import { useRoute } from "../lib/router.ts";
import { isClosed } from "../lib/stages.ts";
import { m } from "../messages.ts";
import { Button } from "../ui/button.tsx";
import { SelectField, TextArea } from "../ui/form.tsx";
import { Icon } from "../ui/icons.tsx";
import { Card, Loaded, PageHeader, PlainText, Section, Tag } from "../ui/layout.tsx";

export function CvPage() {
  const cv = useCv();
  return (
    <>
      <PageHeader
        title={m.pages.cv}
        intro={m.cv.intro}
        actions={cv.data != null && <ReplaceCv />}
      />
      <Loaded resource={cv}>
        {(file) =>
          file ? (
            <Workspace cv={file} />
          ) : (
            <div className="max-w-2xl">
              <UploadArea />
            </div>
          )
        }
      </Loaded>
    </>
  );
}

function Workspace({ cv }: { cv: SavedCv }) {
  const { params } = useRoute();
  const asked = { id: Number(params.get("job")) || null, name: params.get("name") ?? "" };
  const [job, setJob] = useState<JobChoice>(asked.id ? { job_id: asked.id } : {});
  const review = useResource(`review?${JSON.stringify(job)}`, () => api.reviewCv(job));
  const hasJob = job.job_id !== undefined || job.job_description !== undefined;

  return (
    <div className="grid items-start gap-x-10 gap-y-10 lg:grid-cols-[minmax(0,5fr)_minmax(0,8fr)]">
      <div className="space-y-6">
        <JobPicker asked={asked} onChoose={setJob} />
        <ExtractedText cv={cv} />
      </div>
      <div className="space-y-10">
        <div aria-live="polite">
          {review.loading && !review.data && <p className="sr-only">{m.cv.checking}</p>}
          <Loaded resource={review} rows={4}>
            {(result) => (
              <div className="space-y-10">
                <Score review={result} />
                {hasJob && <Keywords review={result} />}
                <Findings findings={result.findings} />
              </div>
            )}
          </Loaded>
        </div>
        <AiHelp job={hasJob ? job : null} />
      </div>
    </div>
  );
}

const PASTE = "paste";

/** Picks what the CV is compared with: nothing, a tracked job, or pasted text. */
function JobPicker({
  asked,
  onChoose,
}: {
  asked: { id: number | null; name: string };
  onChoose: (job: JobChoice) => void;
}) {
  const applications = useApplications();
  const tracked = (applications.data ?? []).filter(
    (each) => each.job_id !== null && !isClosed(each.stage),
  );
  const [choice, setChoice] = useState(asked.id ? String(asked.id) : "");
  const [pasted, setPasted] = useState("");
  const [compared, setCompared] = useState("");
  const askedIsTracked = tracked.some((each) => each.job_id === asked.id);
  // What is shown beside this must be about the text that stands here, so other text chooses nothing.
  const choosePasted = (text: string) =>
    onChoose(compared && text.trim() === compared ? { job_description: compared } : {});

  return (
    <Card>
      <h2 className="text-lg font-bold tracking-tight">{m.cv.matchTitle}</h2>
      <p className="mt-1 mb-5 text-sm text-muted-foreground">{m.cv.matchHint}</p>
      <SelectField
        label={m.cv.matchSource}
        value={choice}
        onChange={(event) => {
          const next = event.target.value;
          setChoice(next);
          if (next === PASTE) choosePasted(pasted);
          else onChoose(next ? { job_id: Number(next) } : {});
        }}
      >
        <option value="">{m.cv.matchNone}</option>
        <option value={PASTE}>{m.cv.matchPaste}</option>
        {asked.id !== null && !askedIsTracked && (
          <optgroup label={m.cv.matchThis}>
            <option value={asked.id}>{asked.name || m.cv.matchThis}</option>
          </optgroup>
        )}
        {tracked.length > 0 && (
          <optgroup label={m.cv.matchTracked}>
            {tracked.map((each) => (
              <option key={each.id} value={each.job_id ?? ""}>
                {m.common.at(each.role, each.company)}
              </option>
            ))}
          </optgroup>
        )}
      </SelectField>
      {choice === PASTE && (
        <form
          className="mt-5"
          onSubmit={(event) => {
            event.preventDefault();
            setCompared(pasted.trim());
            onChoose({ job_description: pasted.trim() });
          }}
        >
          <TextArea
            label={m.cv.pasteLabel}
            rows={8}
            value={pasted}
            placeholder={m.cv.pastePlaceholder}
            onChange={(event) => {
              setPasted(event.target.value);
              choosePasted(event.target.value);
            }}
          />
          <Button look="primary" type="submit" className="mt-3" disabled={!pasted.trim()}>
            {m.cv.compare}
          </Button>
        </form>
      )}
    </Card>
  );
}

function ExtractedText({ cv }: { cv: SavedCv }) {
  const words = cv.text.split(/\s+/).filter(Boolean).length;
  return (
    <Card>
      <h2 className="text-lg font-bold tracking-tight">{m.cv.file}</h2>
      <p className="mt-1 text-sm break-all">{cv.file_name}</p>
      <p className="label-mono mt-1">{m.cv.words(words)}</p>
      <details className="group mt-4 border-t pt-3">
        <summary className="flex min-h-9 items-center gap-2 text-sm font-medium text-accent">
          <Icon name="down" className="size-4 transition-transform group-open:rotate-180" />
          {m.cv.showText}
        </summary>
        <p className="mt-2 mb-3 text-[0.8125rem] leading-relaxed text-muted-foreground">
          {m.cv.textHint}
        </p>
        <section
          aria-label={m.cv.textLabel}
          // A scrolling area has to be reachable with the keyboard.
          // biome-ignore lint/a11y/noNoninteractiveTabindex: see above
          tabIndex={0}
          className="max-h-96 overflow-y-auto rounded-card border bg-background p-4"
        >
          <PlainText text={cv.text} className="font-mono text-xs" />
        </section>
      </details>
    </Card>
  );
}

function scoreWord(score: number): string {
  if (score >= 80) return m.cv.scoreWords.good;
  return score >= 55 ? m.cv.scoreWords.fair : m.cv.scoreWords.low;
}

/** A thin bar. The number beside it says the same thing in words. */
function Meter({ share, className = "h-1.5" }: { share: number; className?: string }) {
  return (
    <div aria-hidden="true" className={`overflow-hidden rounded-full bg-border ${className}`}>
      <div
        className="h-full rounded-full bg-accent"
        style={{ width: `${Math.round(Math.min(1, Math.max(0, share)) * 100)}%` }}
      />
    </div>
  );
}

function Score({ review }: { review: CvReview }) {
  return (
    <section aria-label={m.cv.scoreTitle} className="rounded-card border bg-card">
      <div className="grid sm:grid-cols-[auto_1fr]">
        <div className="flex flex-col justify-center border-b p-6 sm:border-r sm:border-b-0 sm:px-10">
          <p className="label-mono">{m.cv.scoreTitle}</p>
          <p className="mt-1 font-mono text-6xl font-bold tracking-tighter">
            <span aria-hidden="true">{formatNumber(review.score)}</span>
            <span className="sr-only">{m.cv.scoreOf(review.score)}</span>
          </p>
          <p className="mt-2 text-sm font-medium text-accent">{scoreWord(review.score)}</p>
        </div>
        {review.groups.length > 0 && (
          <div className="p-6">
            <h3 className="label-mono mb-4">{m.cv.breakdown}</h3>
            <dl className="space-y-3.5">
              {review.groups.map((part) => (
                <div key={part.group} className="grid grid-cols-[1fr_auto] items-center gap-x-4">
                  <dt className="text-sm">{part.label}</dt>
                  <dd className="label-mono">{m.cv.points(part.earned, part.possible)}</dd>
                  <dd className="col-span-2 mt-1.5" aria-hidden="true">
                    <Meter share={part.possible > 0 ? part.earned / part.possible : 0} />
                  </dd>
                </div>
              ))}
            </dl>
          </div>
        )}
      </div>
      <p className="border-t px-6 py-3.5 text-[0.8125rem] leading-relaxed text-muted-foreground">
        {review.note}
      </p>
    </section>
  );
}

function Keywords({ review }: { review: CvReview }) {
  const groups = [
    {
      title: m.cv.matched,
      words: review.matched,
      none: m.cv.noMatched,
      hint: null,
      icon: "check" as const,
      look: "border-good/40 text-foreground",
      iconLook: "text-good",
    },
    {
      title: m.cv.missing,
      words: review.missing,
      none: m.cv.noMissing,
      hint: review.job?.advice ?? null,
      icon: "plus" as const,
      look: "border-dashed border-control text-foreground",
      iconLook: "text-muted-foreground",
    },
  ];
  const required = new Set(
    review.job?.keywords
      .filter((keyword) => keyword.importance === "required")
      .map((keyword) => keyword.term),
  );
  if (review.matched.length + review.missing.length === 0) {
    return <p className="text-sm text-muted-foreground">{m.cv.noKeywords}</p>;
  }
  return (
    <div className="grid gap-6 sm:grid-cols-2">
      {groups.map((group) => (
        <Section
          key={group.title}
          title={group.title}
          count={formatNumber(group.words.length)}
          hint={group.words.length > 0 ? group.hint : null}
        >
          {group.words.length === 0 ? (
            <p className="text-sm text-muted-foreground">{group.none}</p>
          ) : (
            <ul aria-label={group.title} className="flex flex-wrap gap-2">
              {group.words.map((word) => (
                <li
                  key={word}
                  className={`inline-flex items-center gap-1.5 rounded border px-2 py-1 text-sm ${group.look}`}
                >
                  <Icon name={group.icon} className={`size-3.5 ${group.iconLook}`} />
                  {word}
                  {required.has(word) && (
                    <span className="text-xs text-muted-foreground"> {m.cv.required}</span>
                  )}
                </li>
              ))}
            </ul>
          )}
        </Section>
      ))}
    </div>
  );
}

const SEVERITIES: CvSeverity[] = ["high", "medium", "low", "info"];
const severityLooks: Record<CvSeverity, string> = {
  high: "text-bad",
  medium: "text-warn",
  low: "text-muted-foreground",
  info: "text-muted-foreground",
};

/** The lines a finding is about, as they stand in the text JobHelm read. */
function Places({ finding }: { finding: CvFinding }) {
  if (finding.places.length === 0) {
    return finding.where ? <p className="label-mono mt-2.5">{finding.where}</p> : null;
  }
  return (
    <ul aria-label={m.cv.places} className="mt-3 space-y-1.5 border-l-2 pl-3">
      {finding.places.map((place) => (
        <li key={place.line} className="text-[0.8125rem] leading-snug">
          <span className="label-mono">{m.cv.place(place.line, place.section)}</span>
          <span className="block break-words">{place.excerpt}</span>
        </li>
      ))}
    </ul>
  );
}

function Findings({ findings }: { findings: CvFinding[] }) {
  const headingId = useId();
  if (findings.length === 0) {
    return (
      <Section title={m.cv.findingsTitle}>
        <p className="flex items-center gap-2">
          <Icon name="check" className="size-5 text-good" />
          {m.cv.noFindings}
        </p>
      </Section>
    );
  }
  return (
    <Section title={m.cv.findingsTitle} count={m.cv.findingsCount(findings.length)}>
      <div className="space-y-6">
        {SEVERITIES.map((severity) => {
          const group = findings.filter((finding) => finding.severity === severity);
          if (group.length === 0) return null;
          return (
            <section key={severity} aria-labelledby={`${headingId}-${severity}`}>
              <h3
                id={`${headingId}-${severity}`}
                className={`mb-2 flex items-center gap-2 text-sm font-semibold ${severityLooks[severity]}`}
              >
                <Icon name={severity === "high" || severity === "medium" ? "warning" : "info"} />
                {m.severities[severity]}
              </h3>
              <ul className="divide-y rounded-card border bg-card">
                {group.map((finding) => (
                  <li key={finding.code} className="px-5 py-4">
                    <div className="flex items-start justify-between gap-4">
                      <p className="font-semibold">{finding.message}</p>
                      {finding.points > 0 && <Tag>{m.cv.cost(finding.points)}</Tag>}
                    </div>
                    <p className="mt-1 text-sm leading-relaxed text-muted-foreground">
                      <span className="sr-only">{m.cv.howToFix}: </span>
                      {finding.fix}
                    </p>
                    <Places finding={finding} />
                  </li>
                ))}
              </ul>
            </section>
          );
        })}
      </div>
    </Section>
  );
}
