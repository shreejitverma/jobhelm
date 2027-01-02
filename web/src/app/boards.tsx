import { type FormEvent, type ReactNode, useEffect, useRef, useState } from "react";
import { api, messageOf } from "../api/client.ts";
import { invalidate, useResource } from "../api/store.ts";
import type { BoardStatus, StarterBoard } from "../api/types.ts";
import { formatAgo, formatRelativeDay, formatTime, today } from "../lib/format.ts";
import { keptValue, useKept } from "../lib/kept.ts";
import { href } from "../lib/router.ts";
import { useShown } from "../lib/shown.ts";
import { m } from "../messages.ts";
import { Button, IconButton, LinkButton } from "../ui/button.tsx";
import { ConfirmDialog } from "../ui/dialog.tsx";
import { clearIfSent, SelectField, TextField } from "../ui/form.tsx";
import { Icon } from "../ui/icons.tsx";
import { EmptyState, Facts, Loaded, RowList } from "../ui/layout.tsx";
import { useNotify } from "../ui/toast.tsx";
import { addJobAddress } from "./add-job.tsx";
import { boardsCheck, useBoards, useCatalog } from "./data.ts";
import { RefreshButton } from "./refresh.tsx";

const SHOWN_AT_FIRST = 8;

/** From this day on, Recruitee asks for a token that only the employer has. */
const RECRUITEE_CLOSES = "2027-02-10";

function isClosedService(board: BoardStatus): boolean {
  return board.service === "Recruitee" && board.error !== null && today() >= RECRUITEE_CLOSES;
}

/** Why a board could not be read, in words that say what is going on. */
function reasonFor(board: BoardStatus): string {
  return isClosedService(board) ? m.boards.recruiteeClosed : (board.error ?? "");
}

export function WatchedBoards() {
  const boards = useBoards();
  const [asking, setAsking] = useState<BoardStatus | null>(null);
  return (
    <Loaded resource={boards}>
      {(all) => (
        <>
          {all.length === 0 ? (
            <p className="text-sm text-muted-foreground">{m.boards.empty}</p>
          ) : (
            <RowList label={m.boards.watching}>
              {all.map((board) => (
                <li key={board.key} className="flex items-start gap-3 px-4 py-3 sm:px-5">
                  <div className="min-w-0 flex-1 py-1">
                    <p className="font-semibold">{board.company}</p>
                    <Facts
                      items={[
                        board.service !== board.company && board.service,
                        m.boards.openJobs(board.open_jobs),
                        board.last_read
                          ? m.boards.lastRead(formatAgo(board.last_read))
                          : m.boards.neverRead,
                        board.next_read && m.boards.nextRead(formatTime(board.next_read)),
                      ]}
                    />
                    {board.question && (
                      <p className="mt-2 flex gap-2 text-sm">
                        <Icon name="info" className="mt-0.5 size-4 text-accent" />
                        {board.question}
                      </p>
                    )}
                    {board.error && (
                      <p className="mt-2 flex gap-2 text-sm">
                        <Icon name="warning" className="mt-0.5 size-4 text-warn" />
                        <span>
                          <span className="font-medium text-warn">{m.boards.failed}.</span>{" "}
                          {reasonFor(board)}{" "}
                          {isClosedService(board) && (
                            <a
                              href={addJobAddress}
                              className="text-accent underline underline-offset-4"
                            >
                              {m.boards.pasteJob}
                            </a>
                          )}
                        </span>
                      </p>
                    )}
                  </div>
                  <IconButton
                    icon="trash"
                    label={m.boards.remove(board.company)}
                    onClick={() => setAsking(board)}
                  />
                </li>
              ))}
            </RowList>
          )}
          {asking && <StopWatching board={asking} onClose={() => setAsking(null)} />}
        </>
      )}
    </Loaded>
  );
}

function StopWatching({ board, onClose }: { board: BoardStatus; onClose: () => void }) {
  const notify = useNotify();
  const isShown = useShown();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  const remove = async () => {
    setBusy(true);
    try {
      await api.removeBoard(board.key);
      notify.say(m.boards.removed(board.company));
      onClose();
      await invalidate("boards", "jobs");
    } catch (failure) {
      if (isShown.current) setError(messageOf(failure));
      else notify.problem(messageOf(failure));
      setBusy(false);
    }
  };
  return (
    <ConfirmDialog
      title={m.boards.removeTitle(board.company)}
      body={m.boards.removeBody}
      confirm={m.boards.removeConfirm}
      busy={busy}
      error={error}
      onConfirm={() => void remove()}
      onCancel={onClose}
    />
  );
}

/** The boards whose latest read failed. They may have jobs that JobHelm does not know. */
export function failing(boards: BoardStatus[] | undefined): BoardStatus[] {
  return (boards ?? []).filter((board) => board.error !== null);
}

/** Stands in for "no jobs" when that is not known. */
export function FailingBoards({
  boards,
  children,
}: {
  boards: BoardStatus[];
  children?: ReactNode;
}) {
  return (
    <EmptyState
      icon="warning"
      title={m.boards.failingTitle}
      body={boards
        .map((board) =>
          m.boards.failing(
            board.company,
            reasonFor(board),
            board.last_read && formatAgo(board.last_read),
          ),
        )
        .join(" ")}
    >
      <LinkButton href={href("settings", { section: "boards" })}>{m.boards.seeBoards}</LinkButton>
      {children}
    </EmptyState>
  );
}

/** Why there can be jobs JobHelm does not know, when its boards were not read lately. */
function ageOf(boards: BoardStatus[]): string | null {
  // How old the list is does not depend on a board that fails. That is said next to it.
  const check = boardsCheck(
    boards
      .filter((board) => board.error === null || board.last_read !== null)
      .map((board) => ({ ...board, error: null })),
  );
  if (check.state === "unchecked") return m.boards.uncheckedTitle;
  return check.state === "old" ? m.boards.oldTitle(formatRelativeDay(check.since)) : null;
}

/** Stands in for "no jobs" when nobody has looked lately. */
export function OldBoards({ boards, children }: { boards: BoardStatus[]; children?: ReactNode }) {
  const unchecked = boardsCheck(boards).state === "unchecked";
  return (
    <EmptyState
      icon="jobs"
      title={ageOf(boards) ?? ""}
      body={unchecked ? m.boards.uncheckedBody : m.boards.oldBody}
    >
      <RefreshButton />
      {children}
    </EmptyState>
  );
}

/** The same in one line, above jobs that are shown, and how many boards could not be read. */
export function BoardsAge({ boards }: { boards: BoardStatus[] | undefined }) {
  const age = ageOf(boards ?? []);
  const failed = failing(boards).length;
  return (
    <>
      {age && (
        <p className="mb-3 flex gap-2 text-sm text-muted-foreground">
          <Icon name="info" className="mt-0.5 size-4 text-accent" />
          {age}.
        </p>
      )}
      {failed > 0 && (
        <p className="mb-3 flex gap-2 text-sm text-muted-foreground">
          <Icon name="warning" className="mt-0.5 size-4 text-warn" />
          <span>
            {m.boards.someFailing(failed)}{" "}
            <a
              href={href("settings", { section: "boards" })}
              className="text-accent underline underline-offset-4"
            >
              {m.boards.seeBoards}
            </a>
          </span>
        </p>
      )}
    </>
  );
}

const NO_BOARD = { url: "", company: "" };

export function AddBoard() {
  const notify = useNotify();
  const [{ url, company }, setBoard] = useKept("board", NO_BOARD);
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);
  const isShown = useShown();

  const add = async (event: FormEvent) => {
    event.preventDefault();
    if (!url.trim()) {
      setError(m.boards.urlRequired);
      return;
    }
    setBusy(true);
    setError(undefined);
    try {
      const board = await api.addBoard({
        url: url.trim(),
        ...(company.trim() ? { company: company.trim() } : {}),
      });
      // Watching worked either way, but a failed first read must not look like success.
      if (board.error) notify.problem(m.boards.addedButFailed(board.company));
      else notify.say(m.boards.added(board.company));
      // What was typed while it was being read stays.
      setBoard((now) => ({
        url: clearIfSent(url)(now.url),
        company: clearIfSent(company)(now.company),
      }));
      await invalidate("boards", "jobs");
    } catch (failure) {
      if (isShown.current) setError(messageOf(failure));
      else notify.problem(messageOf(failure));
    } finally {
      setBusy(false);
    }
  };

  return (
    <form noValidate onSubmit={add} className="space-y-4">
      <TextField
        label={m.boards.url}
        type="url"
        inputMode="url"
        placeholder={m.boards.urlPlaceholder}
        value={url}
        error={error}
        hint={m.boards.urlHint}
        onChange={(event) => setBoard((now) => ({ ...now, url: event.target.value }))}
      />
      <TextField
        label={m.boards.company}
        optional
        autoComplete="off"
        value={company}
        onChange={(event) => setBoard((now) => ({ ...now, company: event.target.value }))}
      />
      <Button type="submit" busy={busy} icon="plus">
        {busy ? m.boards.adding : m.boards.add}
      </Button>
    </form>
  );
}

/**
 * One box for every employer. A name searches about 25,000 of them; without one it shows a starter
 * list by kind of work. Each button turns following on or off.
 */
export function FindEmployers() {
  const catalog = useCatalog();
  const boards = useBoards();
  const [name, setName] = useState("");
  const wanted = name.trim();
  // A link that was typed and not added yet must not come back folded away.
  const [linkOpen] = useState(() => keptValue("board") !== undefined);
  return (
    <div>
      <TextField
        label={m.boards.find}
        type="search"
        autoComplete="off"
        value={name}
        hint={m.boards.findHint}
        onChange={(event) => setName(event.target.value)}
      />
      <div className="mt-6">
        {wanted.length >= 2 ? (
          <Loaded resource={boards}>{(watched) => <Found name={wanted} boards={watched} />}</Loaded>
        ) : (
          <Loaded resource={catalog}>
            {(entries) => (
              <Loaded resource={boards}>
                {(watched) => <StarterList entries={entries} watched={watched} />}
              </Loaded>
            )}
          </Loaded>
        )}
      </div>
      <details open={linkOpen} className="group mt-6 border-t pt-4">
        <summary className="inline-flex min-h-9 items-center gap-1.5 text-sm font-medium text-accent underline-offset-4 hover:underline">
          <Icon name="down" className="size-4 transition-transform group-open:rotate-180" />
          {m.boards.notFound}
        </summary>
        <div className="mt-4">
          <AddBoard />
        </div>
      </details>
    </div>
  );
}

const TYPING_PAUSE_MS = 200;

function Found({ name, boards }: { name: string; boards: BoardStatus[] }) {
  // Wait for a pause in typing, and keep the last results on screen until the next ones are here.
  const [asked, setAsked] = useState(name);
  useEffect(() => {
    const timer = setTimeout(() => setAsked(name), TYPING_PAUSE_MS);
    return () => clearTimeout(timer);
  }, [name]);
  const found = useResource(`employers?${asked}`, () => api.searchEmployers(asked));
  const last = useRef<StarterBoard[]>(undefined);
  if (found.data) last.current = found.data;
  const keys = new Set(boards.map((board) => board.key));
  const shown = { ...found, data: found.data ?? (found.error ? undefined : last.current) };
  return (
    <Loaded resource={shown} rows={2}>
      {(entries) =>
        entries.length === 0 ? (
          // While the next search runs, an old empty answer says nothing about it.
          found.data && (
            <p role="status" className="text-sm text-muted-foreground">
              {m.boards.noneFound(asked)}
            </p>
          )
        ) : (
          <ul aria-label={m.boards.found} className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            {entries.map((entry) => (
              <CatalogRow key={entry.board} entry={entry} watched={keys.has(entry.board)} />
            ))}
          </ul>
        )
      }
    </Loaded>
  );
}

function StarterList({ entries, watched }: { entries: StarterBoard[]; watched: BoardStatus[] }) {
  const keys = new Set(watched.map((board) => board.key));
  // New choices come first. The order is set once, so rows stay put while you press buttons.
  const [ordered] = useState(() =>
    [...entries].sort((a, b) => Number(keys.has(a.board)) - Number(keys.has(b.board))),
  );
  const [field, setField] = useState("");
  const [all, setAll] = useState(false);
  const fields = [...new Set(entries.flatMap((entry) => entry.fields))].sort();
  const matches = ordered.filter((entry) => !field || entry.fields.includes(field));
  const shown = all ? matches : matches.slice(0, SHOWN_AT_FIRST);

  return (
    <div>
      <div className="mb-4 flex flex-wrap items-end justify-between gap-4">
        <p className="text-sm font-medium">{m.boards.starter}</p>
        <SelectField
          label={m.boards.catalogField}
          className="w-56"
          value={field}
          onChange={(event) => setField(event.target.value)}
        >
          <option value="">{m.boards.catalogAll}</option>
          {fields.map((each) => (
            <option key={each} value={each}>
              {each}
            </option>
          ))}
        </SelectField>
      </div>
      <ul aria-label={m.boards.catalogTitle} className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        {shown.map((entry) => (
          <CatalogRow key={entry.board} entry={entry} watched={keys.has(entry.board)} />
        ))}
      </ul>
      {shown.length < matches.length && (
        <Button look="quiet" size="small" className="mt-3" onClick={() => setAll(true)}>
          {m.boards.showAll(matches.length)}
        </Button>
      )}
    </div>
  );
}

function CatalogRow({ entry, watched }: { entry: StarterBoard; watched: boolean }) {
  const notify = useNotify();
  const [busy, setBusy] = useState(false);
  const toggle = async () => {
    setBusy(true);
    try {
      if (watched) await api.removeBoard(entry.board);
      else {
        const board = await api.addBoard({ url: entry.board, company: entry.company });
        if (board.error) notify.problem(m.boards.addedButFailed(board.company));
      }
      await invalidate("boards", "jobs");
    } catch (error) {
      notify.problem(messageOf(error));
    } finally {
      setBusy(false);
    }
  };
  return (
    <li className="flex items-center gap-3 rounded-card border bg-card px-4 py-3">
      <div className="min-w-0 flex-1">
        <p className="text-sm font-semibold">{entry.company}</p>
        <p className="text-[0.8125rem] leading-snug text-muted-foreground">
          {entry.fields.length > 0 ? entry.fields.join(", ") : m.boards.on(entry.service)}
        </p>
      </div>
      <Button
        size="small"
        icon={watched ? "check" : "plus"}
        busy={busy}
        aria-label={
          watched ? m.boards.unwatchLabel(entry.company) : m.boards.watchLabel(entry.company)
        }
        className={watched ? "border-accent! bg-accent/10 text-accent" : ""}
        onClick={() => void toggle()}
      >
        {watched ? m.boards.watched : m.boards.watch}
      </Button>
    </li>
  );
}
