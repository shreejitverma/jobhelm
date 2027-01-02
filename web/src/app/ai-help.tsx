import { useState } from "react";
import { api, messageOf } from "../api/client.ts";
import type { AiStatus, AiText, CvAdvice, CvInfo, FactWarning, JobChoice } from "../api/types.ts";
import { forget, keep, keptValue, useKept } from "../lib/kept.ts";
import { href } from "../lib/router.ts";
import { m } from "../messages.ts";
import { Button, LinkButton } from "../ui/button.tsx";
import { RadioChips, TextArea } from "../ui/form.tsx";
import { Card, Loaded, Note, PlainText, Section, Tag } from "../ui/layout.tsx";
import { useNotify } from "../ui/toast.tsx";
import { useAi } from "./data.ts";

type Tool = keyof typeof m.cv.aiTabs;
const TOOLS = (Object.keys(m.cv.aiTabs) as Tool[]).map((value) => ({
  value,
  label: m.cv.aiTabs[value],
}));

/** Says where the text would go, so the user can decide. */
function privacyNote(ai: AiStatus): string {
  if (ai.provider === "anthropic") return m.cv.aiPrivacy("Anthropic");
  const address = ai.base_url ?? "";
  const host = URL.canParse(address) ? new URL(address).hostname : "";
  const here = ["localhost", "127.0.0.1", "[::1]"].includes(host);
  return here ? m.cv.aiPrivacyLocal(address) : m.cv.aiPrivacy(address);
}

export function AiHelp({ cv, job }: { cv: CvInfo; job: JobChoice | null }) {
  const ai = useAi();
  const [tool, setTool] = useKept<Tool>("ai tool", "improve", () => false);
  const [notes, setNotes] = useKept("ai notes", "");
  const [question, setQuestion] = useKept("ai question", "");
  // What was made for the last job waits while no job is chosen, and returns with that job.
  const [last, setLast] = useState(job);
  if (job && JSON.stringify(job) !== JSON.stringify(last)) setLast(job);
  return (
    <Section title={m.cv.aiTitle} actions={<Tag>{m.cv.aiOptional}</Tag>} className="border-t pt-10">
      <Loaded resource={ai} rows={1}>
        {(status) => {
          if (status.provider === null) {
            return (
              <Card className="flex flex-wrap items-center justify-between gap-4">
                <p className="max-w-md text-sm leading-relaxed text-muted-foreground">
                  {m.cv.aiOffBody}
                </p>
                <LinkButton href={href("settings", { section: "ai" })}>{m.cv.aiConnect}</LinkButton>
              </Card>
            );
          }
          const needsJob = <p className="text-sm text-muted-foreground">{m.cv.aiNeedJob}</p>;
          if (!last) return needsJob;
          const jobKey = JSON.stringify(last);
          return (
            <>
              {!job && needsJob}
              <div hidden={!job} className="space-y-5">
                <RadioChips
                  label={m.cv.aiTitle}
                  hideLabel
                  options={TOOLS}
                  value={tool}
                  onChange={setTool}
                />
                <p className="text-[0.8125rem] leading-relaxed text-muted-foreground">
                  {privacyNote(status)}
                </p>
                <p className="text-[0.8125rem] leading-relaxed text-muted-foreground">
                  {m.cv.aiCheckLimits}
                </p>
                {/*
                A new job starts each tool again, so a draft never belongs to the wrong one. The
                tools that are not shown keep their drafts.
              */}
                <div hidden={tool !== "improve"}>
                  <Improve
                    key={jobKey}
                    about={`${cv.id} improve ${jobKey}`}
                    version={cv.updated_at}
                    job={last}
                  />
                </div>
                <div hidden={tool !== "letter"}>
                  <Writer
                    key={jobKey}
                    about={`${cv.id} letter ${jobKey}`}
                    version={cv.updated_at}
                    label={m.cv.letterNotes}
                    placeholder={m.cv.letterNotesPlaceholder}
                    button={m.cv.letterButton}
                    optional
                    input={notes}
                    onInput={setNotes}
                    write={(input) => api.coverLetter(last, input)}
                  />
                </div>
                <div hidden={tool !== "question"}>
                  <Writer
                    key={jobKey}
                    about={`${cv.id} answer ${jobKey}`}
                    version={cv.updated_at}
                    label={m.cv.question}
                    placeholder={m.cv.questionPlaceholder}
                    button={m.cv.questionButton}
                    input={question}
                    onInput={setQuestion}
                    write={(input) => api.answer(last, input)}
                  />
                </div>
              </div>
            </>
          );
        }}
      </Loaded>
    </Section>
  );
}

type Request<T> = {
  busy: boolean;
  error?: string;
  result?: T;
  /** The version of the CV that was sent. */
  version: string;
  /** Tells this try from a later one. */
  turn: number;
};
let turns = 0;

/**
 * Runs one request at a time. Its answer is kept even when the page was left while it was being
 * written. `isOlder` says that the CV was replaced since.
 */
function useRequest<T>(key: string, version: string) {
  const none: Request<T> = { busy: false, version, turn: 0 };
  const [kept] = useKept<Request<T>>(key, none, () => false);

  const run = async (request: () => Promise<T>) => {
    turns += 1;
    const turn = turns;
    // The earlier result stays until there is a new one.
    const before =
      kept.result === undefined ? { version } : { result: kept.result, version: kept.version };
    const show = (next: Partial<Request<T>>) => {
      // It was not typed, so nobody is asked before it goes.
      keep(key, { ...before, busy: false, turn, ...next }, false);
    };
    show({ busy: true });
    const isLatest = () => keptValue<Request<T>>(key)?.turn === turn;
    try {
      const result = await request();
      if (isLatest()) show({ result, version });
    } catch (error) {
      if (isLatest()) show({ error: messageOf(error) });
    }
  };
  return { ...kept, isOlder: kept.version !== version, run, discard: () => forget(key) };
}

function Progress({ busy, error }: { busy: boolean; error: string | undefined }) {
  return (
    <>
      <p role="status" className="text-sm text-muted-foreground empty:hidden">
        {busy ? m.cv.writing : ""}
      </p>
      {error && (
        <Note tone="bad" alert>
          {error}
        </Note>
      )}
    </>
  );
}

function Improve({ about, version, job }: { about: string; version: string; job: JobChoice }) {
  const { busy, error, result, isOlder, run, discard } = useRequest<CvAdvice>(
    `ai ${about}`,
    version,
  );
  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
        <Button
          look={result ? "secondary" : "primary"}
          busy={busy}
          onClick={() => void run(() => api.improveCv(job))}
        >
          {result ? m.cv.improveAgain : m.cv.improveButton}
        </Button>
        {result && !busy && <Button onClick={discard}>{m.cv.aiDiscard}</Button>}
        <p className="text-sm text-muted-foreground">{m.cv.improveHint}</p>
      </div>
      <Progress busy={busy} error={error} />
      {result && isOlder && <OlderCv />}
      {result && <Advice advice={result} isOlder={isOlder} />}
    </div>
  );
}

/** Marks each fact the CV does not have. What to do about them follows in words. */
function Marked({ text, warnings }: { text: string; warnings: FactWarning[] }) {
  const phrases = warnings
    .map((warning) => warning.text)
    .filter(Boolean)
    .sort((a, b) => b.length - a.length)
    .map((phrase) => phrase.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"));
  if (phrases.length === 0) return text;
  // Whole words only, so that "4" is not marked inside "2014".
  const pattern = new RegExp(`(?<![\\p{L}\\p{N}])(${phrases.join("|")})(?![\\p{L}\\p{N}])`, "gu");
  // Every second piece is one of the phrases.
  return text.split(pattern).map((part, index) =>
    index % 2 === 1 ? (
      <mark
        // biome-ignore lint/suspicious/noArrayIndexKey: pieces of one fixed text
        key={index}
        className="rounded-sm bg-warn/20 px-0.5 text-foreground underline decoration-warn decoration-2 underline-offset-4"
      >
        {part}
      </mark>
    ) : (
      part
    ),
  );
}

function FactsToCheck({ warnings }: { warnings: FactWarning[] }) {
  if (warnings.length === 0) return null;
  return (
    <Note tone="warn" title={m.cv.checkFacts}>
      <ul className="list-disc pl-4 text-foreground">
        {warnings.map((warning) => (
          <li key={warning.text}>{warning.message}</li>
        ))}
      </ul>
    </Note>
  );
}

/** The draft may still be wanted, so it stays, and says what it was made from. */
function OlderCv() {
  return <Note tone="warn">{m.cv.olderCv}</Note>;
}

export function Advice({ advice, isOlder = false }: { advice: CvAdvice; isOlder?: boolean }) {
  return (
    <div className="space-y-5">
      {advice.summary && <PlainText text={advice.summary} className="text-sm" />}
      {advice.edits.length === 0 && (
        <p>
          {advice.gaps.length === 0 && advice.left_out === 0
            ? m.cv.improveNone
            : m.cv.improveNoEdits}
        </p>
      )}
      <ol className="space-y-5">
        {advice.edits.map((edit, index) => (
          <li key={edit.original} className="rounded-card border bg-card">
            <h3 className="label-mono border-b px-5 py-3">
              {m.cv.editTitle(index + 1, advice.edits.length)}
            </h3>
            <div className="grid grid-cols-1 sm:grid-cols-2 sm:divide-x">
              <div className="p-5 max-sm:border-b">
                <p className="mb-2 text-[0.8125rem] font-medium text-muted-foreground">
                  {isOlder ? m.cv.beforeOlder : m.cv.before}
                </p>
                <PlainText text={edit.original} className="text-sm text-muted-foreground" />
              </div>
              <div className="p-5">
                <p className="mb-2 text-[0.8125rem] font-medium text-accent">{m.cv.after}</p>
                <p className="text-sm leading-relaxed break-words whitespace-pre-wrap">
                  <Marked text={edit.suggested} warnings={edit.warnings} />
                </p>
              </div>
            </div>
            {edit.warnings.length > 0 && (
              <div className="border-t px-5 py-4">
                <FactsToCheck warnings={edit.warnings} />
              </div>
            )}
            <div className="flex flex-wrap items-center justify-between gap-3 border-t px-5 py-3">
              <p className="min-w-0 flex-1 basis-52 text-[0.8125rem] leading-relaxed text-muted-foreground">
                {edit.reason}
              </p>
              <CopyButton text={edit.suggested} label={m.cv.copySuggestion(index + 1)} />
            </div>
          </li>
        ))}
      </ol>
      {advice.left_out > 0 && (
        <p className="text-sm text-muted-foreground">{m.cv.leftOut(advice.left_out)}</p>
      )}
      {advice.gaps.length > 0 && (
        <div>
          <p className="mb-2 text-sm font-semibold">{m.cv.gaps}</p>
          <ul className="list-disc space-y-1 pl-5 text-sm text-muted-foreground">
            {advice.gaps.map((gap) => (
              <li key={gap}>{gap}</li>
            ))}
          </ul>
        </div>
      )}
    </div>
  );
}

function CopyButton({ text, label }: { text: string; label?: string }) {
  const notify = useNotify();
  return (
    <Button
      size="small"
      icon="copy"
      aria-label={label}
      onClick={() => {
        navigator.clipboard.writeText(text).then(
          () => notify.say(m.common.copied),
          () => notify.problem(m.common.copyFailed),
        );
      }}
    >
      {m.common.copy}
    </Button>
  );
}

function Writer({
  about,
  version,
  label,
  placeholder,
  button,
  optional = false,
  input,
  onInput,
  write,
}: {
  /** What it writes, and for which job. */
  about: string;
  version: string;
  label: string;
  placeholder: string;
  button: string;
  optional?: boolean;
  input: string;
  onInput: (input: string) => void;
  write: (input: string) => Promise<AiText>;
}) {
  const [needed, setNeeded] = useState(false);
  const { busy, error, result, isOlder, run, discard } = useRequest<AiText>(`ai ${about}`, version);
  return (
    <form
      className="space-y-5"
      onSubmit={(event) => {
        event.preventDefault();
        const missing = !optional && !input.trim();
        setNeeded(missing);
        if (!missing) void run(() => write(input.trim()));
      }}
    >
      <TextArea
        label={label}
        optional={optional}
        rows={3}
        value={input}
        placeholder={placeholder}
        error={needed ? m.cv.questionRequired : undefined}
        onChange={(event) => onInput(event.target.value)}
      />
      <div className="flex flex-wrap gap-3">
        <Button look={result ? "secondary" : "primary"} type="submit" busy={busy}>
          {button}
        </Button>
        {result && !busy && <Button onClick={discard}>{m.cv.aiDiscard}</Button>}
      </div>
      <Progress busy={busy} error={error} />
      {result && isOlder && <OlderCv />}
      {result && (
        <Card>
          <div className="mb-4 flex items-start justify-between gap-4">
            <div>
              <h3 className="font-bold">{m.cv.draftTitle}</h3>
              <p className="text-sm text-muted-foreground">{m.cv.draftHint}</p>
            </div>
            <CopyButton text={result.text} />
          </div>
          <p className="max-w-prose text-[0.9375rem] leading-relaxed break-words whitespace-pre-wrap">
            <Marked text={result.text} warnings={result.warnings} />
          </p>
          {result.warnings.length > 0 && (
            <div className="mt-5">
              <FactsToCheck warnings={result.warnings} />
            </div>
          )}
        </Card>
      )}
    </form>
  );
}
