import { type ReactNode, useRef, useState } from "react";
import { api, messageOf } from "../api/client.ts";
import type {
  DateOrder,
  ImportDone,
  ImportField,
  ImportPreview,
  ImportRequest,
  ImportRow,
  Stage,
} from "../api/types.ts";
import { importChanged, useUndoImport } from "../app/imports.tsx";
import { formatDate, formatNumber } from "../lib/format.ts";
import { forget, forgetSaved, keep, keptValue, useKept } from "../lib/kept.ts";
import { href } from "../lib/router.ts";
import { useShown } from "../lib/shown.ts";
import { ALL_STAGES } from "../lib/stages.ts";
import { m } from "../messages.ts";
import { Button, LinkButton } from "../ui/button.tsx";
import { RadioChips, SelectField } from "../ui/form.tsx";
import { Icon } from "../ui/icons.tsx";
import { Card, Facts, Note, PageHeader } from "../ui/layout.tsx";
import { useNotify } from "../ui/toast.tsx";

const FIELDS = Object.keys(m.importing.fields) as ImportField[];
const ROWS_SHOWN = 8;

/** Spreadsheets save in different ways. A file that is not UTF-8 is nearly always Windows-1252. */
async function textOf(file: File): Promise<string> {
  const bytes = await file.arrayBuffer();
  const start = new Uint8Array(bytes.slice(0, 2));
  if (start[0] === 0xff && start[1] === 0xfe) return new TextDecoder("utf-16le").decode(bytes);
  if (start[0] === 0xfe && start[1] === 0xff) return new TextDecoder("utf-16be").decode(bytes);
  try {
    return new TextDecoder("utf-8", { fatal: true }).decode(bytes);
  } catch {
    return new TextDecoder("windows-1252").decode(bytes);
  }
}

const KEPT_AS = "import";

/** The file with the answers so far. They stay when the page is left with Back. */
type Draft = {
  request: ImportRequest;
  /** The last one that the server gave. */
  preview: ImportPreview | null;
  /** `preview` is about `request` as it is now, so what is added is what was seen. */
  isChecked: boolean;
  /** It is being added, and must not be added twice, also by who leaves and comes back. */
  isAdding?: boolean;
};

const hasAnswers = ({ file_name: _, text: __, ...answers }: ImportRequest) =>
  Object.keys(answers).length > 0;

/** Brings in applications from a spreadsheet. Nothing is added before the user has seen it all. */
export function ImportPage() {
  const [draft] = useKept<Draft | null>(KEPT_AS, null);
  const { request, preview = null, isChecked = false, isAdding = false } = draft ?? {};
  const notify = useNotify();
  const isShown = useShown();
  const [done, setDone] = useState<ImportDone>();
  const [failure, setFailure] = useState<string>();
  const [looking, setBusy] = useState(false);
  const busy = looking || isAdding;

  /** Shows what a file and the answers so far would bring. Only the newest request counts. */
  const look = async (next: ImportRequest, before: ImportPreview | null = preview) => {
    const set = (seen: ImportPreview | null, isChecked: boolean) =>
      keep(KEPT_AS, { request: next, preview: seen, isChecked } satisfies Draft, hasAnswers(next));
    const isNewest = () => keptValue<Draft>(KEPT_AS)?.request === next;
    set(before, false);
    setBusy(true);
    setFailure(undefined);
    try {
      const seen = await api.previewImport(next);
      if (isNewest()) set(seen, true);
    } catch (error) {
      if (isNewest()) setFailure(messageOf(error));
    } finally {
      if (isNewest()) setBusy(false);
    }
  };

  const choose = async (file: File | undefined) => {
    if (!file) return;
    forget(KEPT_AS);
    setBusy(false);
    setDone(undefined);
    setFailure(undefined);
    if (/\.(xlsx?|ods|numbers)$/i.test(file.name)) {
      setFailure(m.importing.notCsv);
      return;
    }
    let text: string;
    try {
      text = await textOf(file);
    } catch {
      // It was moved, or it is only in the cloud.
      setFailure(m.importing.unreadable);
      return;
    }
    await look({ file_name: file.name, text }, null);
  };

  const run = async () => {
    if (!draft || !isChecked || isAdding) return;
    const sent: Draft = { ...draft, isAdding: true };
    keep(KEPT_AS, sent, hasAnswers(draft.request));
    setFailure(undefined);
    try {
      const added = await api.runImport(draft.request);
      forgetSaved(KEPT_AS, sent);
      if (isShown.current) setDone(added);
      else notify.say(m.importing.done(added.added));
      void importChanged();
    } catch (error) {
      if (keptValue(KEPT_AS) === sent) keep(KEPT_AS, draft, hasAnswers(draft.request));
      if (isShown.current) setFailure(messageOf(error));
      else notify.problem(messageOf(error));
    }
  };

  const hasNames = request?.has_names ?? (preview?.names_needed ? undefined : preview?.has_names);
  const dateOrder = request?.date_order ?? preview?.date_order;

  return (
    <>
      <PageHeader title={m.importing.title} intro={m.importing.intro} />
      <div className="max-w-3xl space-y-6">
        {done ? (
          <Finished done={done} />
        ) : (
          <Card>
            <p className="mb-5 text-sm text-muted-foreground">{m.importing.how}</p>
            <ChooseFile
              label={request ? m.importing.chooseOther : m.importing.choose}
              busy={isAdding || (busy && !preview)}
              onFile={(file) => void choose(file)}
            />
            {request && <p className="mt-3 text-sm break-all">{request.file_name}</p>}
          </Card>
        )}
        {failure && (
          <Note tone="bad" alert>
            {failure}
          </Note>
        )}
        {preview && request && (
          <fieldset disabled={isAdding} className="min-w-0 space-y-6">
            <Card className={hasNames === undefined ? WAITING : ""}>
              <RadioChips
                label={m.importing.hasNames}
                options={[
                  { value: "yes", label: m.common.yes },
                  { value: "no", label: m.common.no },
                ]}
                value={hasNames === undefined ? "" : hasNames ? "yes" : "no"}
                onChange={(answer) => void look({ ...request, has_names: answer === "yes" })}
              />
              <p className="mt-3 text-sm break-words text-muted-foreground">
                {m.importing.firstRow(firstRow(preview))}
              </p>
            </Card>
            <Columns
              preview={preview}
              fields={request.columns ?? preview.columns.map((column) => column.field)}
              onChange={(columns) => void look({ ...request, columns })}
            />
            {preview.stage_words.length > 0 && (
              <Stages
                preview={preview}
                given={request.stages ?? {}}
                onChange={(word, stage) =>
                  void look({ ...request, stages: { ...request.stages, [word]: stage } })
                }
              />
            )}
            {preview.date_order_needed && (
              <Card className={dateOrder ? "" : WAITING}>
                <RadioChips
                  label={m.importing.dateOrder}
                  options={[
                    { value: "day_first", label: m.importing.dayFirst },
                    { value: "month_first", label: m.importing.monthFirst },
                  ]}
                  value={dateOrder ?? ("" as DateOrder)}
                  onChange={(date_order) => void look({ ...request, date_order })}
                />
              </Card>
            )}
            <Rows
              preview={preview}
              chosen={request.add_anyway ?? []}
              onChoose={(line, anyway) => {
                const others = (request.add_anyway ?? []).filter((each) => each !== line);
                void look({ ...request, add_anyway: anyway ? [...others, line] : others });
              }}
            />
            <div className="sticky bottom-20 flex flex-wrap items-center gap-4 rounded-card border bg-card p-4 nav:bottom-4">
              <div role="status" className="min-w-0 flex-1 basis-52 text-sm">
                {isChecked && isWaiting(preview) && (
                  <p className="flex items-center gap-2 font-semibold">
                    <Icon name="warning" className="size-4 text-warn" />
                    {m.importing.waiting}
                  </p>
                )}
                <p>
                  {isChecked
                    ? (preview.blocked ?? m.importing.ready(preview.to_add, preview.to_skip))
                    : busy
                      ? m.common.loading
                      : m.importing.unchecked}
                </p>
              </div>
              {/* One way on at a time: on a phone, two buttons would cover the question itself. */}
              {!isChecked ? (
                <Button busy={busy} onClick={() => void look(request)}>
                  {m.common.retry}
                </Button>
              ) : isWaiting(preview) ? (
                <Button look="primary" onClick={goToQuestion}>
                  {m.importing.answer}
                </Button>
              ) : (
                <Button
                  look="primary"
                  busy={busy}
                  disabled={preview.blocked !== null}
                  onClick={() => void run()}
                >
                  {m.importing.add(preview.to_add)}
                </Button>
              )}
            </div>
          </fieldset>
        )}
      </div>
    </>
  );
}

/** Marks a question without an answer, for the eye and for `goToQuestion`. */
const WAITING = "waiting border-warn/60";

/** True when nothing can be added before the user has answered something. */
function isWaiting(preview: ImportPreview): boolean {
  return (
    preview.names_needed ||
    (preview.date_order_needed && preview.date_order === null) ||
    preview.stage_words.some((each) => each.stage === null)
  );
}

/** The page can be long, so the button at the bottom leads to the first open question. */
function goToQuestion(): void {
  const first = document.querySelector<HTMLElement>(
    'main .waiting input, main select[aria-invalid="true"]',
  );
  first?.scrollIntoView({ block: "center" });
  first?.focus({ preventScroll: true });
}

/** The first row, as it is in the file. Without names, it is the first application. */
function firstRow(preview: ImportPreview): string {
  const cells = preview.columns.map((column) =>
    preview.has_names ? column.name : (column.samples[0] ?? ""),
  );
  return cells.filter(Boolean).join(", ");
}

export function ChooseFile({
  label,
  accept = ".csv,.tsv,.txt,text/csv",
  busy,
  onFile,
}: {
  label: string;
  accept?: string;
  busy: boolean;
  onFile: (file: File | undefined) => void;
}) {
  const input = useRef<HTMLInputElement>(null);
  return (
    <>
      <input
        ref={input}
        type="file"
        accept={accept}
        aria-label={label}
        tabIndex={-1}
        className="hidden"
        onChange={(event) => {
          onFile(event.target.files?.[0]);
          event.target.value = "";
        }}
      />
      <Button icon="upload" busy={busy} onClick={() => input.current?.click()}>
        {label}
      </Button>
    </>
  );
}

function Part({ title, hint, children }: { title: string; hint: string; children: ReactNode }) {
  return (
    <Card>
      <h2 className="text-lg font-bold tracking-tight">{title}</h2>
      <p className="mt-1 mb-5 text-sm text-muted-foreground">{hint}</p>
      {children}
    </Card>
  );
}

function Columns({
  preview,
  fields,
  onChange,
}: {
  preview: ImportPreview;
  /** What each column holds as the user has it now, whether the server took that or not. */
  fields: ImportField[];
  onChange: (fields: ImportField[]) => void;
}) {
  return (
    <Part title={m.importing.columns} hint={m.importing.columnsHint}>
      <ul className="divide-y">
        {preview.columns.map((column, index) => (
          <li
            // biome-ignore lint/suspicious/noArrayIndexKey: the columns of one file never move
            key={index}
            className="grid grid-cols-1 items-center gap-3 py-3 first:pt-0 last:pb-0 sm:grid-cols-[1fr_14rem]"
          >
            <div className="min-w-0">
              <p className="font-medium break-words">{column.name}</p>
              <p className="truncate text-[0.8125rem] text-muted-foreground">
                {column.samples.join(", ") || m.importing.emptyColumn}
              </p>
            </div>
            <SelectField
              label={m.importing.columnHolds(column.name)}
              hideLabel
              value={fields[index] ?? column.field}
              onChange={(event) =>
                onChange(
                  fields.map((field, at) =>
                    at === index ? (event.target.value as ImportField) : field,
                  ),
                )
              }
            >
              {FIELDS.map((field) => (
                <option key={field} value={field}>
                  {m.importing.fields[field]}
                </option>
              ))}
            </SelectField>
          </li>
        ))}
      </ul>
    </Part>
  );
}

function Stages({
  preview,
  given,
  onChange,
}: {
  preview: ImportPreview;
  /** The answers so far. */
  given: NonNullable<ImportRequest["stages"]>;
  onChange: (word: string, stage: Stage) => void;
}) {
  return (
    <Part title={m.importing.stages} hint={m.importing.stagesHint}>
      <ul className="divide-y">
        {preview.stage_words.map(({ word, count, stage: guess }) => {
          const stage = given[word] ?? guess;
          return (
            <li
              key={word}
              className="grid grid-cols-1 items-center gap-3 py-3 first:pt-0 last:pb-0 sm:grid-cols-[1fr_14rem]"
            >
              <p className="min-w-0 break-words">
                <span className="font-medium">{word}</span>{" "}
                <span className="text-[0.8125rem] text-muted-foreground">
                  {m.importing.times(count)}
                </span>
              </p>
              <SelectField
                label={m.importing.wordMeans(word)}
                hideLabel
                value={stage ?? ""}
                error={stage === null ? m.importing.stageNeeded : undefined}
                onChange={(event) => onChange(word, event.target.value as Stage)}
              >
                {stage === null && <option value="">{m.importing.chooseStage}</option>}
                {ALL_STAGES.map((each) => (
                  <option key={each} value={each}>
                    {m.stages[each]}
                  </option>
                ))}
              </SelectField>
            </li>
          );
        })}
      </ul>
    </Part>
  );
}

type Choice = {
  /** The file has a column with the way a job was found. */
  asksWay: boolean;
  /** Lines to add although they look like copies. */
  chosen: number[];
  onChoose: (line: number, anyway: boolean) => void;
};

function Rows({ preview, ...given }: { preview: ImportPreview } & Omit<Choice, "asksWay">) {
  const asksWay = preview.columns.some((column) => column.field === "found_through");
  const choice = { ...given, asksWay };
  const skipped = preview.rows.filter((row) => row.skipped !== null);
  const added = preview.rows.filter((row) => row.skipped === null);
  return (
    <>
      {skipped.length > 0 && (
        <Part title={m.importing.skippedTitle(skipped.length)} hint={m.importing.skippedHint}>
          <RowItems rows={skipped} label={m.importing.skippedTitle(skipped.length)} {...choice} />
        </Part>
      )}
      {added.length > 0 && (
        <Part title={m.importing.addedTitle(added.length)} hint={m.importing.addedHint}>
          <RowItems rows={added} label={m.importing.addedTitle(added.length)} {...choice} />
        </Part>
      )}
    </>
  );
}

function RowItems({
  rows,
  label,
  asksWay,
  chosen,
  onChoose,
}: { rows: ImportRow[]; label: string } & Choice) {
  const [all, setAll] = useState(false);
  // Rows with something to read come first, so that a remark is not hidden behind a button.
  const sorted = [...rows].sort((a, b) => b.remarks.length - a.remarks.length || a.line - b.line);
  const shown = all ? sorted : sorted.slice(0, ROWS_SHOWN);
  return (
    <>
      <ul aria-label={label} className="divide-y">
        {shown.map((row) => (
          <li key={row.line} className="py-3 first:pt-0 last:pb-0">
            <p className="font-medium break-words">
              {[row.company, row.role].filter(Boolean).join(", ") || m.importing.emptyRow}
            </p>
            <Facts
              items={[
                m.importing.line(row.line),
                row.stage && m.stages[row.stage],
                row.applied_on && formatDate(row.applied_on),
                row.found_through
                  ? m.importing.found(m.foundThrough[row.found_through])
                  : asksWay && m.importing.found(m.importing.notFound),
              ]}
            />
            {row.url && <p className="mt-1 text-sm break-all text-muted-foreground">{row.url}</p>}
            {(row.next_action || row.next_action_on) && (
              <p className="mt-1 text-sm break-words">
                {m.importing.next(
                  [row.next_action, row.next_action_on && formatDate(row.next_action_on)]
                    .filter(Boolean)
                    .join(", "),
                )}
              </p>
            )}
            {row.notes && (
              <p className="mt-1 max-h-40 overflow-y-auto text-sm break-words whitespace-pre-line text-muted-foreground">
                {row.notes}
              </p>
            )}
            {[...(row.skipped ? [row.skipped] : []), ...row.remarks].map((remark) => (
              <p key={remark} className="mt-1 flex gap-2 text-sm">
                <Icon name="info" className="mt-0.5 size-4 text-muted-foreground" />
                {remark}
              </p>
            ))}
            {row.is_copy && (
              <Button
                size="small"
                className="mt-2"
                aria-label={m.importing.anywayLabel(row.line, chosen.includes(row.line))}
                onClick={() => onChoose(row.line, !chosen.includes(row.line))}
              >
                {chosen.includes(row.line) ? m.importing.leaveOut : m.importing.addAnyway}
              </Button>
            )}
          </li>
        ))}
      </ul>
      {shown.length < rows.length && (
        <Button look="quiet" size="small" className="mt-3" onClick={() => setAll(true)}>
          {m.importing.showAll(rows.length)}
        </Button>
      )}
    </>
  );
}

function Finished({ done }: { done: ImportDone }) {
  const { undo, busy } = useUndoImport();
  const { id } = done;
  return (
    <Card>
      <p className="flex items-center gap-3 text-lg font-bold">
        <Icon name="check" className="size-5 text-good" />
        {m.importing.done(done.added)}
      </p>
      {done.duplicates > 0 && (
        <p className="mt-1 text-sm text-muted-foreground">
          {m.importing.duplicates(done.duplicates)}
        </p>
      )}
      <div className="mt-5 flex flex-wrap gap-3">
        <LinkButton look="primary" href={href("pipeline", { view: "table", finished: true })}>
          {m.importing.see}
        </LinkButton>
        {id !== null && (
          <Button busy={busy} onClick={() => void undo(id)}>
            {m.importing.undo(formatNumber(done.added))}
          </Button>
        )}
      </div>
    </Card>
  );
}
