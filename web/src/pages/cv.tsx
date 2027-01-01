import { type FormEvent, useId, useState } from "react";
import { api, isConflict, messageOf } from "../api/client.ts";
import { invalidate, peekResource, setResource, useResource } from "../api/store.ts";
import type {
  CvAnswer,
  CvFinding,
  CvInfo,
  CvQuestion,
  CvReview,
  CvSeverity,
  JobChoice,
} from "../api/types.ts";
import { AiHelp } from "../app/ai-help.tsx";
import { useApplications, useCv, useCvs } from "../app/data.ts";
import { CvFileButton, UploadArea } from "../app/upload.tsx";
import { formatDate, formatNumber } from "../lib/format.ts";
import { navigate, useRoute } from "../lib/router.ts";
import { isClosed } from "../lib/stages.ts";
import { m } from "../messages.ts";
import { Button } from "../ui/button.tsx";
import { ConfirmDialog } from "../ui/dialog.tsx";
import { SelectField, TextArea, TextField } from "../ui/form.tsx";
import { Icon } from "../ui/icons.tsx";
import { Card, Loaded, PageHeader, PlainText, Section, Tag } from "../ui/layout.tsx";
import { useNotify } from "../ui/toast.tsx";

export function CvPage() {
  const cvs = useCvs();
  const { params } = useRoute();
  return (
    <Loaded resource={cvs}>
      {(all) => {
        const asked = Number(params.get("cv"));
        // The main one comes first.
        const chosen = all.find((each) => each.id === asked) ?? all[0];
        return (
          <>
            <PageHeader
              title={m.pages.cv}
              intro={m.cv.intro}
              actions={chosen && <CvFileButton label={m.cv.addAnother} replaces={null} />}
            />
            {chosen ? (
              <Workspace key={chosen.id} info={chosen} all={all} />
            ) : (
              <div className="max-w-2xl">
                <UploadArea />
              </div>
            )}
          </>
        );
      }}
    </Loaded>
  );
}

function Workspace({ info, all }: { info: CvInfo; all: CvInfo[] }) {
  const { params } = useRoute();
  const asked = { id: Number(params.get("job")) || null, name: params.get("name") ?? "" };
  const [job, setJob] = useState<JobChoice>(asked.id ? { job_id: asked.id } : {});
  const choice: JobChoice = { ...job, cv_id: info.id };
  const review = useResource(`review?${JSON.stringify(choice)}`, () => api.reviewCv(choice));
  const hasJob = job.job_id !== undefined || job.job_description !== undefined;

  return (
    <div className="grid items-start gap-x-10 gap-y-10 lg:grid-cols-[minmax(0,5fr)_minmax(0,8fr)]">
      <div className="space-y-6">
        {all.length > 1 && <CvPicker info={info} all={all} />}
        <JobPicker asked={asked} onChoose={setJob} />
        <CvCard info={info} />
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
        <Remember cv={info} />
        <AiHelp job={hasJob ? choice : null} />
      </div>
    </div>
  );
}

function CvPicker({ info, all }: { info: CvInfo; all: CvInfo[] }) {
  return (
    <Card>
      <SelectField
        label={m.cv.which}
        value={info.id}
        onChange={(event) => navigate("cv", { cv: event.target.value }, true)}
      >
        {all.map((each) => (
          <option key={each.id} value={each.id}>
            {each.is_main ? m.cv.mainOption(each.name) : each.name}
          </option>
        ))}
      </SelectField>
    </Card>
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

/** The CV itself: its name, its file, what JobHelm read, and what can be done with it. */
function CvCard({ info }: { info: CvInfo }) {
  const notify = useNotify();
  const [renaming, setRenaming] = useState(false);
  const [name, setName] = useState(info.name);
  const [nameError, setNameError] = useState<string>();
  const [removing, setRemoving] = useState(false);

  const run = async (work: () => Promise<unknown>, done: string) => {
    try {
      await work();
      await invalidate("cvs", "cv", "applications");
      notify.say(done);
      return true;
    } catch (error) {
      notify.problem(messageOf(error));
      if (isConflict(error)) void invalidate("cvs", "cv");
      return false;
    }
  };
  const rename = async (event: FormEvent) => {
    event.preventDefault();
    setNameError(undefined);
    try {
      await api.renameCv(info.id, name);
      await invalidate("cvs", "cv", "applications");
      setRenaming(false);
    } catch (error) {
      setNameError(messageOf(error));
    }
  };

  return (
    <Card>
      <div className="flex items-start justify-between gap-3">
        <h2 className="min-w-0 text-lg font-bold tracking-tight break-words">{info.name}</h2>
        {info.is_main && <Tag tone="accent">{m.cv.main}</Tag>}
      </div>
      {info.file_name && <p className="mt-1 text-sm break-all">{info.file_name}</p>}
      <p className="label-mono mt-1">{m.cv.updated(formatDate(info.updated_at))}</p>
      {renaming && (
        <form onSubmit={rename} className="mt-4 flex items-end gap-3">
          <TextField
            label={m.cv.name}
            className="min-w-0 flex-1"
            value={name}
            error={nameError}
            autoComplete="off"
            onChange={(event) => setName(event.target.value)}
          />
          <Button type="submit">{m.common.save}</Button>
        </form>
      )}
      <div className="mt-4 flex flex-wrap gap-2">
        <CvFileButton label={m.cv.replace} replaces={info} />
        {!renaming && (
          <Button look="quiet" size="small" onClick={() => setRenaming(true)}>
            {m.cv.rename}
          </Button>
        )}
        {!info.is_main && (
          <Button
            look="quiet"
            size="small"
            onClick={() => void run(() => api.setMainCv(info.id), m.cv.mainNow(info.name))}
          >
            {m.cv.makeMain}
          </Button>
        )}
        <Button look="quiet" size="small" icon="trash" onClick={() => setRemoving(true)}>
          {m.common.remove}
        </Button>
      </div>
      <ExtractedText id={info.id} />
      {removing && (
        <ConfirmDialog
          title={m.cv.removeTitle(info.name)}
          body={info.applications > 0 ? m.cv.removeUsed(info.applications) : m.cv.removeBody}
          confirm={m.common.remove}
          onConfirm={async () => {
            await run(() => api.deleteCv(info), m.cv.removed(info.name));
            setRemoving(false);
          }}
          onCancel={() => setRemoving(false)}
        />
      )}
    </Card>
  );
}

function ExtractedText({ id }: { id: number }) {
  const [open, setOpen] = useState(false);
  const cv = useCv(open ? id : null);
  return (
    <details
      className="group mt-4 border-t pt-3"
      onToggle={(event) => setOpen(event.currentTarget.open)}
    >
      <summary className="flex min-h-9 items-center gap-2 text-sm font-medium text-accent">
        <Icon name="down" className="size-4 transition-transform group-open:rotate-180" />
        {m.cv.showText}
      </summary>
      <p className="mt-2 mb-3 text-[0.8125rem] leading-relaxed text-muted-foreground">
        {m.cv.textHint}
      </p>
      {open && (
        <Loaded resource={cv} rows={1}>
          {(saved) => (
            <section
              aria-label={m.cv.textLabel}
              // A scrolling area has to be reachable with the keyboard.
              // biome-ignore lint/a11y/noNoninteractiveTabindex: see above
              tabIndex={0}
              className="max-h-96 overflow-y-auto rounded-card border bg-background p-4"
            >
              <PlainText text={saved.text} className="font-mono text-xs" />
            </section>
          )}
        </Loaded>
      )}
    </details>
  );
}

/** Questions that help people remember what they did. The answers are private notes. */
function Remember({ cv }: { cv: CvInfo }) {
  const [open, setOpen] = useState(false);
  const [kind, setKind] = useState("");
  const sets = useResource(open ? "cv-questions" : null, api.cvQuestions);
  const answers = useResource(open ? `cv-answers?${cv.id}` : null, () => api.cvAnswers(cv.id));
  if (!open) {
    return (
      <Card className="flex flex-wrap items-center justify-between gap-4">
        <div className="min-w-0 flex-1 basis-64">
          <h2 className="font-bold">{m.cv.rememberTitle}</h2>
          <p className="mt-1 text-sm text-muted-foreground">{m.cv.rememberHint}</p>
        </div>
        <Button onClick={() => setOpen(true)}>{m.cv.rememberOpen}</Button>
      </Card>
    );
  }
  return (
    <Section title={m.cv.rememberTitle} hint={m.cv.rememberPrivate}>
      <Loaded resource={sets} rows={2}>
        {(all) => {
          const chosen = all.find((set) => set.kind === kind);
          return (
            <div className="space-y-5">
              <SelectField
                label={m.cv.workKind}
                value={kind}
                hint={chosen?.jobs}
                onChange={(event) => setKind(event.target.value)}
              >
                <option value="">{m.cv.workKindChoose}</option>
                {all.map((set) => (
                  <option key={set.kind} value={set.kind}>
                    {set.label}
                  </option>
                ))}
              </SelectField>
              {chosen && (
                <Loaded resource={answers} rows={2}>
                  {(given) => (
                    <ol className="space-y-6">
                      {chosen.questions.map((question) => (
                        <Question
                          key={question.ask}
                          cv={cv}
                          question={question}
                          given={given.find((each) => each.question === question.ask)}
                        />
                      ))}
                    </ol>
                  )}
                </Loaded>
              )}
            </div>
          );
        }}
      </Loaded>
    </Section>
  );
}

/**
 * What was typed and not kept yet, and the version it is based on. So it is still there after
 * looking at another page, and still cannot replace a newer note unseen.
 */
const unsaved = new Map<string, { text: string; based: string | null }>();

function Question({
  cv,
  question,
  given,
}: {
  cv: CvInfo;
  question: CvQuestion;
  given: CvAnswer | undefined;
}) {
  const draftKey = `${cv.id} ${question.ask}`;
  const [start] = useState(() => unsaved.get(draftKey));
  const [text, setText] = useState(start?.text ?? given?.answer ?? "");
  const [based, setBased] = useState(start ? start.based : (given?.updated_at ?? null));
  const [kept, setKept] = useState(given?.answer ?? "");
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);

  const save = async (event: FormEvent) => {
    event.preventDefault();
    setBusy(true);
    setError(undefined);
    try {
      const change = { question: question.ask, answer: text, based_on: based };
      const saved = await api.setCvAnswer(cv.id, change);
      setBased(saved?.updated_at ?? null);
      // The list this came from has to know, or coming back here would show the old note.
      const all = peekResource<CvAnswer[]>(`cv-answers?${cv.id}`) ?? [];
      const others = all.filter((each) => each.question !== question.ask);
      setResource(`cv-answers?${cv.id}`, saved ? [...others, saved] : others);
      const now = saved?.answer ?? "";
      setKept(now);
      // Words typed while it was being saved stay.
      setText((current) => (current === text ? now : current));
      const since = unsaved.get(draftKey);
      if (since && since.text !== text) {
        unsaved.set(draftKey, { text: since.text, based: saved?.updated_at ?? null });
      } else unsaved.delete(draftKey);
      void invalidate("cvs");
    } catch (failure) {
      setError(messageOf(failure));
      if (isConflict(failure)) {
        // What was typed stays here. Saving again replaces the other version, if the user wants.
        const all = await api.cvAnswers(cv.id).catch(() => null);
        const now = all?.find((each) => each.question === question.ask);
        if (all) setBased(now?.updated_at ?? null);
      }
    } finally {
      setBusy(false);
    }
  };

  return (
    <li>
      <form onSubmit={save}>
        <TextArea
          label={question.ask}
          rows={2}
          value={text}
          hint={m.cv.starter(question.starter)}
          error={error}
          onChange={(event) => {
            setText(event.target.value);
            unsaved.set(draftKey, { text: event.target.value, based });
          }}
        />
        <div className="mt-2 flex flex-wrap items-center gap-3">
          <Button type="submit" size="small" busy={busy} disabled={text.trim() === kept}>
            {m.cv.keepNote}
          </Button>
          {kept !== "" && text.trim() === kept && (
            <span role="status" className="label-mono">
              {m.cv.noteKept}
            </span>
          )}
        </div>
      </form>
    </li>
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
      icon: "check" as const,
      look: "border-good/40 text-foreground",
      iconLook: "text-good",
    },
    {
      title: m.cv.missing,
      words: review.missing,
      none: m.cv.noMissing,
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
  const general = (review.job?.keywords ?? []).filter((keyword) => keyword.general !== null);
  if (review.matched.length + review.missing.length + review.possible.length === 0) {
    return <p className="text-sm text-muted-foreground">{m.cv.noKeywords}</p>;
  }
  return (
    <div className="space-y-5">
      {typeof review.job?.coverage === "number" && (
        <p className="text-sm">{m.cv.coverage(review.job.coverage)}</p>
      )}
      {review.job && (
        <p className="text-sm leading-relaxed text-muted-foreground">{review.job.advice}</p>
      )}
      <div className="grid gap-6 sm:grid-cols-2">
        {groups.map((group) => (
          <Section key={group.title} title={group.title} count={formatNumber(group.words.length)}>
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
      {general.map(({ term, general: said }) => (
        <p key={term} className="text-sm">
          {m.cv.general(said ?? "", term)}
        </p>
      ))}
      {review.possible.length > 0 && (
        <Section title={m.cv.possible} hint={m.cv.possibleHint}>
          <ul aria-label={m.cv.possible} className="flex flex-wrap gap-2">
            {review.possible.map((word) => (
              <li key={word} className="rounded border px-2 py-1 text-sm">
                {word}
              </li>
            ))}
          </ul>
        </Section>
      )}
      <p className="text-sm text-muted-foreground">{m.cv.aStart}</p>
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

/** A name or a product can look like a slip. The user knows better, and JobHelm remembers. */
function AcceptWords({ words }: { words: string[] }) {
  const notify = useNotify();
  const change = async (word: string, right: boolean) => {
    try {
      await (right ? api.acceptWord(word) : api.forgetWord(word));
      await invalidate("review", "cv-words");
      return true;
    } catch (error) {
      notify.problem(messageOf(error));
      return false;
    }
  };
  return (
    <div className="mt-3 flex flex-wrap gap-2">
      {words.map((word) => (
        <Button
          key={word}
          size="small"
          icon="check"
          onClick={async () => {
            if (!(await change(word, true))) return;
            notify.say(m.cv.wordKept(word), {
              label: m.common.undo,
              run: () => void change(word, false),
            });
          }}
        >
          {m.cv.wordRight(word)}
        </Button>
      ))}
    </div>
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
                    {finding.words.length > 0 && <AcceptWords words={finding.words} />}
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
