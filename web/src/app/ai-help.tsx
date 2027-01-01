import { type ReactNode, useEffect, useRef, useState } from "react";
import { api, messageOf } from "../api/client.ts";
import type { AiStatus, CvAdvice, JobChoice } from "../api/types.ts";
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

/** Names where the text would go, so the user can decide. */
function destination(ai: AiStatus): string {
  if (ai.provider === "anthropic") return "Anthropic";
  return ai.base_url ?? ai.provider ?? "";
}

export function AiHelp({ job }: { job: JobChoice | null }) {
  const ai = useAi();
  const [tool, setTool] = useState<Tool>("improve");
  return (
    <Section title={m.cv.aiTitle} actions={<Tag>{m.cv.aiOptional}</Tag>} className="border-t pt-10">
      <Loaded resource={ai} rows={1}>
        {(status) => {
          if (!status.connected) {
            return (
              <Card className="flex flex-wrap items-center justify-between gap-4">
                <p className="max-w-md text-sm leading-relaxed text-muted-foreground">
                  {m.cv.aiOffBody}
                </p>
                <LinkButton href={href("settings", { section: "ai" })}>{m.cv.aiConnect}</LinkButton>
              </Card>
            );
          }
          if (!job) return <p className="text-sm text-muted-foreground">{m.cv.aiNeedJob}</p>;
          const jobKey = JSON.stringify(job);
          return (
            <div className="space-y-5">
              <RadioChips
                label={m.cv.aiTitle}
                hideLabel
                options={TOOLS}
                value={tool}
                onChange={setTool}
              />
              <p className="text-[0.8125rem] leading-relaxed text-muted-foreground">
                {m.cv.aiPrivacy(destination(status))}
              </p>
              {/* A new job starts each tool again, so a draft never belongs to the wrong one. */}
              {tool === "improve" && <Improve key={jobKey} job={job} />}
              {tool === "letter" && (
                <Writer
                  key={`letter${jobKey}`}
                  label={m.cv.letterNotes}
                  placeholder={m.cv.letterNotesPlaceholder}
                  button={m.cv.letterButton}
                  optional
                  write={(notes) => api.coverLetter(job, notes)}
                />
              )}
              {tool === "question" && (
                <Writer
                  key={`question${jobKey}`}
                  label={m.cv.question}
                  placeholder={m.cv.questionPlaceholder}
                  button={m.cv.questionButton}
                  write={(question) => api.answer(job, question)}
                />
              )}
            </div>
          );
        }}
      </Loaded>
    </Section>
  );
}

/** Runs one request at a time and ignores its answer if the user has moved on. */
function useRequest<T>() {
  const [state, setState] = useState<{ busy: boolean; error?: string; result?: T }>({
    busy: false,
  });
  const open = useRef(true);
  useEffect(() => {
    open.current = true;
    return () => {
      open.current = false;
    };
  }, []);
  const run = async (request: () => Promise<T>) => {
    setState((before) => ({ busy: true, ...(before.result ? { result: before.result } : {}) }));
    try {
      const result = await request();
      if (open.current) setState({ busy: false, result });
    } catch (error) {
      if (open.current) setState({ busy: false, error: messageOf(error) });
    }
  };
  return { ...state, run };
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

function Improve({ job }: { job: JobChoice }) {
  const { busy, error, result, run } = useRequest<CvAdvice>();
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
        <p className="text-sm text-muted-foreground">{m.cv.improveHint}</p>
      </div>
      <Progress busy={busy} error={error} />
      {result && <Advice advice={result} />}
    </div>
  );
}

/** Marks each phrase the CV does not state. The words "Check these facts" follow in text too. */
function marked(text: string, phrases: string[]): ReactNode {
  const found = phrases.filter((phrase) => phrase && text.includes(phrase));
  if (found.length === 0) return text;
  const pattern = new RegExp(
    `(${found
      .sort((a, b) => b.length - a.length)
      .map((phrase) => phrase.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"))
      .join("|")})`,
  );
  return text.split(pattern).map((part, index) =>
    found.includes(part) ? (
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

export function Advice({ advice }: { advice: CvAdvice }) {
  if (advice.edits.length === 0) return <p>{m.cv.improveNone}</p>;
  return (
    <div className="space-y-5">
      {advice.summary && <PlainText text={advice.summary} className="text-sm" />}
      <ol className="space-y-5">
        {advice.edits.map((edit, index) => (
          <li key={edit.before + edit.after} className="rounded-card border bg-card">
            <h3 className="label-mono border-b px-5 py-3">
              {m.cv.editTitle(index + 1, advice.edits.length)}
            </h3>
            <div className="grid sm:grid-cols-2 sm:divide-x">
              <div className="p-5 max-sm:border-b">
                <p className="mb-2 text-[0.8125rem] font-medium text-muted-foreground">
                  {m.cv.before}
                </p>
                <PlainText text={edit.before} className="text-sm text-muted-foreground" />
              </div>
              <div className="p-5">
                <p className="mb-2 text-[0.8125rem] font-medium text-accent">{m.cv.after}</p>
                <p className="text-sm leading-relaxed break-words whitespace-pre-wrap">
                  {marked(edit.after, edit.check)}
                </p>
              </div>
            </div>
            {edit.check.length > 0 && (
              <div className="border-t px-5 py-4">
                <Note tone="warn" title={m.cv.checkFacts}>
                  <ul className="list-disc pl-4 text-foreground">
                    {edit.check.map((fact) => (
                      <li key={fact}>{fact}</li>
                    ))}
                  </ul>
                  <p className="mt-1">{m.cv.checkFactsBody}</p>
                </Note>
              </div>
            )}
            <div className="flex flex-wrap items-center justify-between gap-3 border-t px-5 py-3">
              <p className="min-w-0 flex-1 basis-52 text-[0.8125rem] leading-relaxed text-muted-foreground">
                {edit.reason}
              </p>
              <CopyButton text={edit.after} label={m.cv.copySuggestion(index + 1)} />
            </div>
          </li>
        ))}
      </ol>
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
  label,
  placeholder,
  button,
  optional = false,
  write,
}: {
  label: string;
  placeholder: string;
  button: string;
  optional?: boolean;
  write: (input: string) => Promise<{ text: string }>;
}) {
  const [input, setInput] = useState("");
  const [needed, setNeeded] = useState(false);
  const { busy, error, result, run } = useRequest<{ text: string }>();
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
        onChange={(event) => setInput(event.target.value)}
      />
      <Button look={result ? "secondary" : "primary"} type="submit" busy={busy}>
        {button}
      </Button>
      <Progress busy={busy} error={error} />
      {result && (
        <Card>
          <div className="mb-4 flex items-start justify-between gap-4">
            <div>
              <h3 className="font-bold">{m.cv.draftTitle}</h3>
              <p className="text-sm text-muted-foreground">{m.cv.draftHint}</p>
            </div>
            <CopyButton text={result.text} />
          </div>
          <PlainText text={result.text} className="max-w-prose text-[0.9375rem]" />
        </Card>
      )}
    </form>
  );
}
