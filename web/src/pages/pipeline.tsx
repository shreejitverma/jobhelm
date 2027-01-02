import { type DragEvent, useEffect, useRef, useState } from "react";
import type { Application, Stage } from "../api/types.ts";
import { useApplications, useTracker } from "../app/data.ts";
import { usePanels } from "../app/panels.tsx";
import { daysFromToday, formatDate, formatNumber, formatRelativeDay } from "../lib/format.ts";
import { href, navigate, useRoute } from "../lib/router.ts";
import { ALL_STAGES, CLOSED_STAGES, isClosed, isSent, OPEN_STAGES } from "../lib/stages.ts";
import { m } from "../messages.ts";
import { Button, LinkButton } from "../ui/button.tsx";
import { Checkbox, RadioChips } from "../ui/form.tsx";
import { Icon } from "../ui/icons.tsx";
import { EmptyState, Loaded, PageHeader, StageDot, StageTag } from "../ui/layout.tsx";
import { ChoiceMenu } from "../ui/menu.tsx";

type View = "board" | "table";

export function PipelinePage() {
  const { params } = useRoute();
  const view: View = params.get("view") === "table" ? "table" : "board";
  const showClosed = params.get("finished") === "true";
  const [filter, setFilter] = useState("");
  const applications = useApplications();
  const { addApplication } = usePanels();

  const go = (next: { view?: View; finished?: boolean }) => {
    const chosen = { view, finished: showClosed, ...next };
    navigate(
      "pipeline",
      { view: chosen.view === "table" ? "table" : null, finished: chosen.finished },
      true,
    );
  };

  return (
    <>
      <PageHeader
        title={m.pages.pipeline}
        intro={m.pipeline.intro}
        actions={
          <Button look="primary" icon="plus" onClick={() => addApplication()}>
            {m.pipeline.add}
          </Button>
        }
      />
      <Loaded resource={applications} rows={4}>
        {(all) => {
          if (all.length === 0) {
            return (
              <EmptyState icon="pipeline" title={m.pipeline.emptyTitle} body={m.pipeline.emptyBody}>
                <LinkButton look="primary" href={href("jobs")}>
                  {m.pipeline.findJobs}
                </LinkButton>
                <LinkButton href={href("import")}>{m.pipeline.importInstead}</LinkButton>
              </EmptyState>
            );
          }
          const word = filter.trim().toLocaleLowerCase();
          const matching = all.filter((each) =>
            `${each.company} ${each.role}`.toLocaleLowerCase().includes(word),
          );
          const shown = matching.filter((each) => showClosed || !isClosed(each.stage));
          return (
            <>
              <div className="mb-5 flex flex-wrap items-center gap-x-6 gap-y-3">
                <RadioChips
                  label={m.pipeline.view}
                  hideLabel
                  options={[
                    { value: "board", label: m.pipeline.board },
                    { value: "table", label: m.pipeline.table },
                  ]}
                  value={view}
                  onChange={(next) => go({ view: next })}
                />
                <input
                  type="search"
                  aria-label={m.pipeline.search}
                  placeholder={m.pipeline.search}
                  value={filter}
                  onChange={(event) => setFilter(event.target.value)}
                  className="field min-w-0 flex-1 basis-52 sm:max-w-72"
                />
                <Checkbox
                  label={m.pipeline.showClosed}
                  checked={showClosed}
                  onChange={(finished) => go({ finished })}
                />
              </div>
              {shown.length === 0 && matching.length > 0 ? (
                <EmptyState
                  icon={word ? "search" : "pipeline"}
                  title={(word ? m.pipeline.onlyClosedTitle : m.pipeline.allClosedTitle)(
                    matching.length,
                  )}
                  body={word ? m.pipeline.onlyClosedBody : m.pipeline.allClosedBody}
                >
                  <Button onClick={() => go({ finished: true })}>{m.pipeline.showClosed}</Button>
                </EmptyState>
              ) : shown.length === 0 && word ? (
                <EmptyState
                  icon="search"
                  title={m.pipeline.noMatchTitle}
                  body={m.pipeline.noMatchBody}
                >
                  <Button onClick={() => setFilter("")}>{m.pipeline.clearSearch}</Button>
                </EmptyState>
              ) : view === "table" ? (
                <Table applications={shown} />
              ) : (
                <Board applications={shown} showClosed={showClosed} />
              )}
            </>
          );
        }}
      </Loaded>
    </>
  );
}

const byUrgency = (a: Application, b: Application) =>
  (a.next_action_on ?? "9999").localeCompare(b.next_action_on ?? "9999") ||
  b.updated_at.localeCompare(a.updated_at);

function Board({ applications, showClosed }: { applications: Application[]; showClosed: boolean }) {
  const tracker = useTracker();
  const [dragged, setDragged] = useState<Application | null>(null);
  const board = useRef<HTMLDivElement>(null);
  const movedId = useRef<number | null>(null);

  const move = (application: Application, stage: Stage, keepFocus: boolean) => {
    if (keepFocus) movedId.current = application.id;
    void tracker.move(application, stage);
  };

  // The card is drawn again in its new column. Keyboard users stay on it.
  // biome-ignore lint/correctness/useExhaustiveDependencies: runs after the cards are redrawn
  useEffect(() => {
    if (movedId.current === null) return;
    board.current?.querySelector<HTMLElement>(`[data-move="${movedId.current}"]`)?.focus();
    movedId.current = null;
  }, [applications]);

  const column = (stage: Stage) => (
    <Column
      key={stage}
      stage={stage}
      applications={applications.filter((each) => each.stage === stage).sort(byUrgency)}
      dragged={dragged}
      onDrag={setDragged}
      onMove={move}
    />
  );

  return (
    <div ref={board}>
      <p className="mb-4 hidden text-sm text-muted-foreground nav:block">{m.pipeline.dragHint}</p>
      <div className="grid grid-cols-1 gap-4 nav:grid-cols-5 nav:gap-3">
        {OPEN_STAGES.map(column)}
      </div>
      {showClosed && (
        <div className="mt-4 grid gap-4 nav:mt-6 nav:grid-cols-3 nav:gap-3">
          {CLOSED_STAGES.map(column)}
        </div>
      )}
    </div>
  );
}

function Column({
  stage,
  applications,
  dragged,
  onDrag,
  onMove,
}: {
  stage: Stage;
  applications: Application[];
  dragged: Application | null;
  onDrag: (application: Application | null) => void;
  onMove: (application: Application, stage: Stage, keepFocus: boolean) => void;
}) {
  const [over, setOver] = useState(false);
  const accepts = dragged !== null && dragged.stage !== stage;

  const allow = (event: DragEvent) => {
    if (!accepts) return;
    event.preventDefault();
    event.dataTransfer.dropEffect = "move";
    setOver(true);
  };

  return (
    <section
      aria-label={`${m.stages[stage]}, ${m.pipeline.columnCount(applications.length)}`}
      data-stage={stage}
      onDragEnter={allow}
      onDragOver={allow}
      onDragLeave={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget as Node | null)) setOver(false);
      }}
      onDrop={(event) => {
        event.preventDefault();
        setOver(false);
        if (accepts) onMove(dragged, stage, false);
        onDrag(null);
      }}
      className={`min-w-0 rounded-card border p-2.5 transition-colors nav:min-h-64 ${
        accepts && over
          ? "border-accent bg-accent/10"
          : accepts
            ? "border-dashed border-accent/50"
            : "bg-card"
      }`}
    >
      <h2 className="flex items-center gap-2 px-1.5 pt-1 pb-3 text-sm font-semibold">
        <StageDot stage={stage} />
        {m.stages[stage]}
        <span className="label-mono ml-auto">{formatNumber(applications.length)}</span>
      </h2>
      {applications.length === 0 ? (
        <p className="px-1.5 pb-2 text-sm text-muted-foreground">
          {accepts ? m.pipeline.dropHere(m.stages[stage]) : m.pipeline.emptyColumn}
        </p>
      ) : (
        <ul className="space-y-2">
          {applications.map((application) => (
            <BoardCard
              key={application.id}
              application={application}
              dragging={dragged?.id === application.id}
              onDrag={onDrag}
              onMove={onMove}
            />
          ))}
        </ul>
      )}
    </section>
  );
}

const STAGE_OPTIONS = ALL_STAGES.map((value) => ({ value, label: m.stages[value] }));

function BoardCard({
  application,
  dragging,
  onDrag,
  onMove,
}: {
  application: Application;
  dragging: boolean;
  onDrag: (application: Application | null) => void;
  onMove: (application: Application, stage: Stage, keepFocus: boolean) => void;
}) {
  const { openApplication } = usePanels();
  const { company, role, next_action, next_action_on, applied_on, created_at } = application;
  const isUndated = applied_on === null && isSent(application.stage);
  const late =
    next_action_on !== null && !isClosed(application.stage) && daysFromToday(next_action_on) < 0;
  return (
    <li
      draggable
      onDragStart={(event) => {
        event.dataTransfer.effectAllowed = "move";
        event.dataTransfer.setData("text/plain", `${role}, ${company}`);
        onDrag(application);
      }}
      onDragEnd={() => onDrag(null)}
      className={`relative rounded-card border bg-background p-3 transition-colors hover:border-control nav:cursor-grab ${dragging ? "opacity-40" : ""}`}
    >
      <button
        type="button"
        onClick={() => openApplication(application.id)}
        className="block w-full text-left text-sm leading-snug font-semibold after:absolute after:inset-0 after:rounded-card"
      >
        {role}
      </button>
      <p className="mt-0.5 text-[0.8125rem] text-muted-foreground">{company}</p>
      {next_action && (
        <p className="mt-2.5 border-l-2 border-accent/60 pl-2 text-[0.8125rem] leading-snug">
          {next_action}
          {next_action_on && (
            <span className={`label-mono mt-0.5 block ${late ? "text-warn!" : ""}`}>
              {late
                ? m.today.overdue(formatRelativeDay(next_action_on))
                : formatRelativeDay(next_action_on)}
            </span>
          )}
        </p>
      )}
      <div className="mt-1.5 -mb-1 flex flex-wrap items-center justify-between gap-x-2">
        <span className={`label-mono ${isUndated ? "" : "whitespace-nowrap"}`}>
          {applied_on
            ? m.pipeline.sentOn(formatDate(applied_on))
            : isUndated
              ? m.pipeline.sentUnknown
              : m.pipeline.savedOn(formatDate(created_at))}
        </span>
        <ChoiceMenu
          label={m.pipeline.moveLabel(role, company)}
          title={m.pipeline.moveMenu}
          options={STAGE_OPTIONS}
          current={application.stage}
          onChoose={(stage) => onMove(application, stage, true)}
          buttonProps={{ "data-move": String(application.id) }}
          className="relative z-10 -mr-1.5 ml-auto inline-flex min-h-11 items-center gap-1 rounded px-2 text-[0.8125rem] font-medium text-muted-foreground hover:bg-muted hover:text-accent nav:min-h-7"
        >
          {m.pipeline.move}
          <Icon name="down" className="size-3.5" />
        </ChoiceMenu>
      </div>
    </li>
  );
}

const SORTS = ["company", "role", "stage", "applied_on", "next_action_on", "updated_at"] as const;
type SortKey = (typeof SORTS)[number];
type Sort = { key: SortKey; down: boolean };

/** Empty values always go last, whichever way the column is sorted. */
export function sortApplications(applications: Application[], { key, down }: Sort): Application[] {
  const text = (each: Application) =>
    key === "stage" ? String(ALL_STAGES.indexOf(each.stage)) : (each[key] ?? "");
  return [...applications].sort((a, b) => {
    const [left, right] = [text(a), text(b)];
    if (left === "" || right === "") return left === right ? 0 : left === "" ? 1 : -1;
    const order = left.localeCompare(right, undefined, { sensitivity: "base" });
    return down ? -order : order;
  });
}

// On small screens the less urgent columns step aside. Opening the row shows everything.
const columnClass: Record<SortKey, string> = {
  company: "",
  role: "max-sm:hidden",
  stage: "",
  applied_on: "max-nav:hidden",
  next_action_on: "max-lg:hidden",
  updated_at: "max-sm:hidden",
};

function Table({ applications }: { applications: Application[] }) {
  const { openApplication } = usePanels();
  const [sort, setSort] = useState<Sort>({ key: "updated_at", down: true });
  return (
    <div className="overflow-hidden rounded-card border bg-card">
      <table className="w-full text-left text-sm">
        <caption className="sr-only">{m.pipeline.tableCaption}</caption>
        <thead className="border-b">
          <tr>
            {SORTS.map((key) => {
              const active = sort.key === key;
              return (
                <th
                  key={key}
                  scope="col"
                  aria-sort={active ? (sort.down ? "descending" : "ascending") : undefined}
                  className={`font-medium ${columnClass[key]}`}
                >
                  <button
                    type="button"
                    onClick={() => setSort({ key, down: active ? !sort.down : false })}
                    className={`flex min-h-11 w-full items-center gap-1.5 px-4 -outline-offset-2! hover:text-foreground ${active ? "text-foreground" : "text-muted-foreground"}`}
                  >
                    {m.pipeline.columns[key]}
                    <Icon
                      name={active ? (sort.down ? "down" : "up") : "sort"}
                      className={`size-3.5 ${active ? "text-accent" : "opacity-60"}`}
                    />
                  </button>
                </th>
              );
            })}
          </tr>
        </thead>
        <tbody className="divide-y">
          {sortApplications(applications, sort).map((application) => (
            <tr key={application.id} className="relative hover:bg-muted">
              <th scope="row" className="px-4 py-3 font-semibold">
                <button
                  type="button"
                  onClick={() => openApplication(application.id)}
                  className="text-left after:absolute after:inset-0"
                >
                  {application.company}
                  <span className="sr-only">, {m.common.open}</span>
                </button>
                <span className="block font-normal text-muted-foreground sm:hidden">
                  {application.role}
                </span>
              </th>
              <td className={`px-4 py-3 ${columnClass.role}`}>{application.role}</td>
              <td className="px-4 py-3">
                <StageTag stage={application.stage} />
              </td>
              <td className={`px-4 py-3 whitespace-nowrap ${columnClass.applied_on}`}>
                {application.applied_on ? (
                  formatDate(application.applied_on)
                ) : (
                  <span className="text-muted-foreground">
                    {application.stage === "saved" && m.pipeline.notSent}
                    {isSent(application.stage) && m.pipeline.dayUnknown}
                  </span>
                )}
              </td>
              <td className={`px-4 py-3 ${columnClass.next_action_on}`}>
                {application.next_action ? (
                  <>
                    {application.next_action}
                    {application.next_action_on && (
                      <span className="text-muted-foreground">
                        , {formatRelativeDay(application.next_action_on)}
                      </span>
                    )}
                  </>
                ) : null}
              </td>
              <td className={`px-4 py-3 whitespace-nowrap ${columnClass.updated_at}`}>
                {formatRelativeDay(application.updated_at)}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
