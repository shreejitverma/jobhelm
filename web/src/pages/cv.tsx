import { type FormEvent, useEffect, useId, useRef, useState } from "react";
import { api, isConflict, messageOf } from "../api/client.ts";
import { invalidate, peekResource, setResource, useResource } from "../api/store.ts";
import type {
  Application,
  CvAnswer,
  CvFinding,
  CvInfo,
  CvQuestion,
  CvReview,
  CvSeverity,
  JobChoice,
  SavedCv,
} from "../api/types.ts";
import { AiHelp } from "../app/ai-help.tsx";
import { Conflict } from "../app/conflict.tsx";
import { useApplications, useCv, useCvs } from "../app/data.ts";
import { CvFileButton, PastedCv, UploadArea } from "../app/upload.tsx";
import { formatDate, formatNumber } from "../lib/format.ts";
import { forget, forgetAllOf, forgetSaved, keep, keptValue, useKept } from "../lib/kept.ts";
import { navigate, useRoute } from "../lib/router.ts";
import { useShown } from "../lib/shown.ts";
import { isClosed } from "../lib/stages.ts";
import { m } from "../messages.ts";
import { Button } from "../ui/button.tsx";
import { ConfirmDialog, useUnsaved } from "../ui/dialog.tsx";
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
              actions={
                chosen && (
                  <CvFileButton
                    label={m.cv.addAnother}
                    replaces={null}
                    onAdded={(cv) => navigate("cv", { cv: cv.id }, true)}
                  />
                )
              }
            />
            {chosen ? (
              <>
                <PastedCv />
                <Workspace key={chosen.id} info={chosen} all={all} />
              </>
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

const PASTE = "paste";

type NamedJob = { id: number; name: string };

/** What the CV is compared with. It stays when another page is opened, and so does pasted text. */
type Comparison = {
  /** Nothing, `PASTE`, or the id of a job. */
  choice: string;
  /** The job the user came from, which need not be in the pipeline. */
  offered: NamedJob | null;
  /** The tracked job that was chosen last. It can leave the pipeline while it is still compared. */
  picked: NamedJob | null;
  pasted: string;
  /** The pasted text that was last compared. */
  compared: string;
};
const NO_COMPARISON: Comparison = {
  choice: "",
  offered: null,
  picked: null,
  pasted: "",
  compared: "",
};

/** A job in the address is what the user asked for last, so it comes before an earlier choice. */
function useComparison() {
  const { params } = useRoute();
  const asked = Number(params.get("job")) || null;
  const name = params.get("name") ?? "";
  const [kept, setKept] = useKept("cv comparison", NO_COMPARISON, (now) => now.pasted !== "");
  const comparison: Comparison =
    asked === null ? kept : { ...kept, choice: String(asked), offered: { id: asked, name } };
  useEffect(() => {
    if (asked === null) return;
    setKept((now) => ({ ...now, choice: String(asked), offered: { id: asked, name } }));
  }, [asked, name, setKept]);
  const change = (next: Partial<Comparison>) => {
    setKept({ ...comparison, ...next });
    // From here on the address no longer says which job it is.
    if (asked !== null) navigate("cv", { cv: params.get("cv") }, true);
  };
  return [comparison, change] as const;
}

/** What is shown must be about the text as it stands, so text that changed since chooses nothing. */
function jobOf({ choice, pasted, compared }: Comparison): JobChoice | null {
  if (choice === PASTE) {
    return compared && pasted.trim() === compared ? { job_description: compared } : null;
  }
  return choice ? { job_id: Number(choice) } : null;
}

function Workspace({ info, all }: { info: CvInfo; all: CvInfo[] }) {
  const [comparison, setComparison] = useComparison();
  const job = jobOf(comparison);
  const choice: JobChoice = { ...job, cv_id: info.id };
  const review = useResource(`review?${JSON.stringify(choice)}`, () => api.reviewCv(choice));
  const hasJob = job !== null;

  return (
    <div className="grid grid-cols-1 items-start gap-x-10 gap-y-10 lg:grid-cols-[minmax(0,5fr)_minmax(0,8fr)]">
      <div className="space-y-6">
        {all.length > 1 && <CvPicker info={info} all={all} />}
        <JobPicker comparison={comparison} onChange={setComparison} />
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
        <AiHelp cv={info} job={hasJob ? choice : null} />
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

/** Picks what the CV is compared with: nothing, a tracked job, or pasted text. */
function JobPicker({
  comparison: { choice, offered, picked, pasted },
  onChange,
}: {
  comparison: Comparison;
  onChange: (next: Partial<Comparison>) => void;
}) {
  const applications = useApplications();
  const tracked = (applications.data ?? []).filter(
    (each) => each.job_id !== null && !isClosed(each.stage),
  );
  const nameOf = (job: Application) => m.common.at(job.role, job.company);
  const untracked = [offered, picked?.id === offered?.id ? null : picked].filter(
    (job) => job !== null && !tracked.some((each) => each.job_id === job.id),
  );
  const choose = (value: string) => {
    const job = tracked.find((each) => String(each.job_id) === value);
    onChange({
      choice: value,
      ...(job?.job_id ? { picked: { id: job.job_id, name: nameOf(job) } } : {}),
    });
  };

  return (
    <Card>
      <h2 className="text-lg font-bold tracking-tight">{m.cv.matchTitle}</h2>
      <p className="mt-1 mb-5 text-sm text-muted-foreground">{m.cv.matchHint}</p>
      <SelectField
        label={m.cv.matchSource}
        value={choice}
        onChange={(event) => choose(event.target.value)}
      >
        <option value="">{m.cv.matchNone}</option>
        <option value={PASTE}>{m.cv.matchPaste}</option>
        {untracked.length > 0 && (
          <optgroup label={m.cv.matchThis}>
            {untracked.map((job) => (
              <option key={job?.id} value={job?.id}>
                {job?.name || m.cv.matchThis}
              </option>
            ))}
          </optgroup>
        )}
        {tracked.length > 0 && (
          <optgroup label={m.cv.matchTracked}>
            {tracked.map((each) => (
              <option key={each.id} value={each.job_id ?? ""}>
                {nameOf(each)}
              </option>
            ))}
          </optgroup>
        )}
      </SelectField>
      {applications.error !== undefined && applications.data === undefined && (
        <div className="mt-4">
          <Loaded resource={applications}>{() => null}</Loaded>
        </div>
      )}
      {choice === PASTE && (
        <form
          className="mt-5"
          onSubmit={(event) => {
            event.preventDefault();
            onChange({ compared: pasted.trim() });
          }}
        >
          <TextArea
            label={m.cv.pasteLabel}
            rows={8}
            value={pasted}
            placeholder={m.cv.pastePlaceholder}
            onChange={(event) => onChange({ pasted: event.target.value })}
          />
          <Button look="primary" type="submit" className="mt-3" disabled={!pasted.trim()}>
            {m.cv.compare}
          </Button>
        </form>
      )}
    </Card>
  );
}

/** Notes and a new name that were typed for a CV, by the CV, so that they go when it goes. */
const typedFor = (id: number, what: string) => `typed for cv ${id} ${what}`;

/** The CV itself: its name, its file, what JobHelm read, and what can be done with it. */
function CvCard({ info }: { info: CvInfo }) {
  const notify = useNotify();
  // Null while it is not being renamed.
  const keptName = typedFor(info.id, "name");
  const [name, setName] = useKept<string | null>(keptName, null, (now) => now !== info.name);
  const renaming = name !== null;
  const [nameError, setNameError] = useState<string>();
  const [naming, setNaming] = useState(false);
  const isShown = useShown();
  const [changingText, setChangingText] = useKept(
    typedFor(info.id, "text is open"),
    false,
    () => false,
  );
  const [removing, setRemoving] = useState(false);
  const [deleting, setDeleting] = useState(false);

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
    if (name === null) return;
    setNaming(true);
    setNameError(undefined);
    try {
      await api.renameCv(info.id, name);
      await invalidate("cvs", "cv", "applications");
      forgetSaved(keptName, name);
    } catch (error) {
      if (isShown.current) setNameError(messageOf(error));
      else notify.problem(messageOf(error));
    } finally {
      setNaming(false);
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
          <fieldset disabled={naming} className="min-w-0 flex-1">
            <TextField
              label={m.cv.name}
              value={name}
              error={nameError}
              autoComplete="off"
              onChange={(event) => setName(event.target.value)}
            />
          </fieldset>
          <Button type="submit" busy={naming}>
            {m.common.save}
          </Button>
        </form>
      )}
      <div className="mt-4 flex flex-wrap gap-2">
        <CvFileButton label={m.cv.replace} replaces={info} />
        {!changingText && (
          <Button look="quiet" size="small" onClick={() => setChangingText(true)}>
            {m.cv.changeText}
          </Button>
        )}
        {!renaming && (
          <Button look="quiet" size="small" onClick={() => setName(info.name)}>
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
      {changingText && <ChangeText info={info} onClose={() => setChangingText(false)} />}
      <ExtractedText id={info.id} />
      {removing && (
        <ConfirmDialog
          title={m.cv.removeTitle(info.name)}
          body={info.applications > 0 ? m.cv.removeUsed(info.applications) : m.cv.removeBody}
          confirm={m.common.remove}
          busy={deleting}
          onConfirm={async () => {
            setDeleting(true);
            if (await run(() => api.deleteCv(info), m.cv.removed(info.name))) {
              forgetAllOf(`typed for cv ${info.id}`);
              forgetAllOf(`ai ${info.id}`);
            }
            setDeleting(false);
            setRemoving(false);
          }}
          onCancel={() => setRemoving(false)}
        />
      )}
    </Card>
  );
}

/** For someone without a file: the text as JobHelm has it, to correct or to paste again. */
function ChangeText({ info, onClose }: { info: CvInfo; onClose: () => void }) {
  const cv = useCv(info.id);
  return (
    <div className="mt-5 border-t pt-5">
      <Loaded resource={cv} rows={2}>
        {(saved) => <TextForm saved={saved} onClose={onClose} />}
      </Loaded>
    </div>
  );
}

function TextForm({ saved, onClose }: { saved: SavedCv; onClose: () => void }) {
  const notify = useNotify();
  const isShown = useShown();
  const key = typedFor(saved.id, "text");
  // Typed text stays with the version it was made from, so it cannot replace a newer one unseen.
  const [draft, setDraft] = useKept(
    key,
    { text: saved.text, from: saved },
    (now) => now.text !== now.from.text,
  );
  const { text, from } = draft;
  const [newer, setNewer] = useState<SavedCv>();
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);
  const close = () => {
    forget(key);
    onClose();
  };
  const unsaved = useUnsaved(text !== from.text, close, true);

  const save = async (event: FormEvent) => {
    event.preventDefault();
    setBusy(true);
    setError(undefined);
    try {
      const changed = await api.replaceCv(from, text);
      await invalidate("cvs", "cv", "review");
      notify.say(m.cv.uploaded(changed.name));
      forgetSaved(key, draft);
      onClose();
    } catch (failure) {
      if (!isShown.current) notify.problem(messageOf(failure));
      const now = isConflict(failure) ? await api.cv(saved.id).catch(() => undefined) : undefined;
      if (now) setNewer(now);
      else setError(messageOf(failure));
      setBusy(false);
    }
  };
  const continueFrom = (now: SavedCv, kept: string) => {
    setDraft({ text: kept, from: now });
    setNewer(undefined);
    void invalidate("cvs", "cv", "review");
  };

  return (
    <form onSubmit={save} className="space-y-4">
      {newer && (
        <Conflict
          title={m.cv.conflictTitle}
          body={m.cv.conflictBody}
          newer={[{ label: m.cv.conflictText, value: startOf(newer.text), changedHere: true }]}
          onKeep={() => continueFrom(newer, text)}
          onUseNewer={() => continueFrom(newer, newer.text)}
        />
      )}
      <fieldset disabled={busy} className="min-w-0">
        <TextArea
          label={m.cv.pasteCvLabel}
          rows={14}
          value={text}
          hint={saved.file_name ? m.cv.textInstead : undefined}
          error={error}
          onChange={(event) => setDraft((now) => ({ ...now, text: event.target.value }))}
        />
      </fieldset>
      <div className="flex flex-wrap gap-2">
        <Button
          type="submit"
          look="primary"
          busy={busy}
          disabled={newer !== undefined || !text.trim() || text === from.text}
        >
          {m.cv.saveText}
        </Button>
        <Button look="quiet" onClick={unsaved.close}>
          {m.common.cancel}
        </Button>
      </div>
      {unsaved.question}
    </form>
  );
}

/** Enough of a long text to recognise it. The whole of it is under "Show the text". */
const startOf = (text: string) => (text.length > 300 ? `${text.slice(0, 300).trim()}...` : text);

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
  // Notes that were typed and not kept would be out of sight if this came back closed.
  const [{ open, kind }, setShown] = useKept(
    "cv questions",
    { open: false, kind: "" },
    () => false,
  );
  const setOpen = (next: boolean) => setShown((now) => ({ ...now, open: next }));
  const setKind = (next: string) => setShown((now) => ({ ...now, kind: next }));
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

/** What was typed and not kept yet, and the note it was made from. */
type Draft = { text: string; from: CvAnswer | null };

function Question({
  cv,
  question,
  given,
}: {
  cv: CvInfo;
  question: CvQuestion;
  given: CvAnswer | undefined;
}) {
  const key = typedFor(cv.id, `note ${question.ask}`);
  // Typed text stays with the version it was made from, so it cannot replace a newer one unseen.
  const [{ text, from }, setDraft] = useKept<Draft>(
    key,
    { text: given?.answer ?? "", from: given ?? null },
    (now) => now.text.trim() !== (now.from?.answer ?? ""),
  );
  /** The note as another window left it, until the user has chosen. Null: it was removed there. */
  const [newer, setNewer] = useState<CvAnswer | null>();
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);
  const notify = useNotify();
  const isShown = useShown();
  const field = useRef<HTMLLIElement>(null);
  const stored = from?.answer ?? "";

  /** The list these come from has to know, or coming back here would show the old note. */
  const remember = (note: CvAnswer | null) => {
    const all = peekResource<CvAnswer[]>(`cv-answers?${cv.id}`) ?? [];
    const others = all.filter((each) => each.question !== question.ask);
    setResource(`cv-answers?${cv.id}`, note ? [...others, note] : others);
  };
  const continueFrom = (note: CvAnswer | null, kept?: string) => {
    remember(note);
    if (kept === undefined) forget(key);
    else keep(key, { text: kept, from: note } satisfies Draft);
    setNewer(undefined);
    field.current?.querySelector("textarea")?.focus();
  };

  const save = async (event: FormEvent) => {
    event.preventDefault();
    if (newer !== undefined) return;
    setBusy(true);
    setError(undefined);
    try {
      const change = {
        question: question.ask,
        answer: text,
        based_on: from?.updated_at ?? null,
      };
      const saved = await api.setCvAnswer(cv.id, change);
      remember(saved);
      // Words typed while it was being saved stay.
      const now = keptValue<Draft>(key)?.text ?? text;
      if (now === text) forget(key);
      else keep(key, { text: now, from: saved } satisfies Draft);
      void invalidate("cvs");
    } catch (failure) {
      if (!isShown.current) notify.problem(messageOf(failure));
      const all = isConflict(failure) ? await api.cvAnswers(cv.id).catch(() => null) : null;
      if (all) setNewer(all.find((each) => each.question === question.ask) ?? null);
      else setError(messageOf(failure));
    } finally {
      setBusy(false);
    }
  };

  return (
    <li ref={field}>
      <form onSubmit={save}>
        <TextArea
          label={question.ask}
          rows={2}
          value={text}
          hint={m.cv.starter(question.starter)}
          error={error}
          onChange={(event) => setDraft((now) => ({ ...now, text: event.target.value }))}
        />
        {newer !== undefined && (
          <div className="mt-3">
            <Conflict
              title={m.cv.noteConflictTitle}
              body={m.cv.noteConflictBody}
              newer={[{ label: m.cv.note, value: newer?.answer ?? "", changedHere: true }]}
              onKeep={() => continueFrom(newer, text)}
              onUseNewer={() => continueFrom(newer)}
            />
          </div>
        )}
        <div className="mt-2 flex flex-wrap items-center gap-3">
          <Button
            type="submit"
            size="small"
            busy={busy}
            disabled={text.trim() === stored || newer !== undefined}
          >
            {m.cv.keepNote}
          </Button>
          {stored !== "" && text.trim() === stored && (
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
      <div className="grid grid-cols-1 sm:grid-cols-[auto_1fr]">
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
      hint: undefined,
      icon: "check" as const,
      look: "border-good/40 text-foreground",
      iconLook: "text-good",
    },
    {
      title: m.cv.missing,
      words: review.missing,
      none: m.cv.noMissing,
      hint: m.cv.missingHint,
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
  const lineOf = new Map(review.job?.keywords.map((keyword) => [keyword.term, keyword.line]));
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
      <div className="grid grid-cols-1 gap-6 sm:grid-cols-2">
        {groups.map((group) => (
          <Section
            key={group.title}
            title={group.title}
            count={formatNumber(group.words.length)}
            hint={group.words.length > 0 ? group.hint : undefined}
          >
            {group.words.length === 0 ? (
              <p className="text-sm text-muted-foreground">{group.none}</p>
            ) : (
              <ul aria-label={group.title} className="flex flex-wrap gap-2">
                {group.words.map((word) => (
                  <li key={word} className={lineOf.get(word) ? "w-full" : ""}>
                    <span
                      className={`inline-flex items-center gap-1.5 rounded border px-2 py-1 text-sm ${group.look}`}
                    >
                      <Icon name={group.icon} className={`size-3.5 ${group.iconLook}`} />
                      {word}
                      {required.has(word) && (
                        <span className="text-xs text-muted-foreground"> {m.cv.required}</span>
                      )}
                    </span>
                    {lineOf.get(word) && (
                      <q className="mt-1 block text-[0.8125rem] break-words text-muted-foreground">
                        {lineOf.get(word)}
                      </q>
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
