import { type FormEvent, type ReactNode, useState } from "react";
import { api, messageOf } from "../api/client.ts";
import { invalidate } from "../api/store.ts";
import type { BoardStatus, CatalogEntry } from "../api/types.ts";
import { formatAgo, formatTime } from "../lib/format.ts";
import { href } from "../lib/router.ts";
import { m } from "../messages.ts";
import { Button, IconButton, LinkButton } from "../ui/button.tsx";
import { ConfirmDialog } from "../ui/dialog.tsx";
import { clearIfSent, SelectField, TextField } from "../ui/form.tsx";
import { Icon } from "../ui/icons.tsx";
import { EmptyState, Facts, Loaded, RowList } from "../ui/layout.tsx";
import { useNotify } from "../ui/toast.tsx";
import { useBoards, useCatalog } from "./data.ts";

const SHOWN_AT_FIRST = 8;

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
                    {board.error && (
                      <p className="mt-2 flex gap-2 text-sm">
                        <Icon name="warning" className="mt-0.5 size-4 text-warn" />
                        <span>
                          <span className="font-medium text-warn">{m.boards.failed}.</span>{" "}
                          {board.error}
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
      setError(messageOf(failure));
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
            board.error ?? "",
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

export function AddBoard() {
  const notify = useNotify();
  const [url, setUrl] = useState("");
  const [company, setCompany] = useState("");
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);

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
      setUrl(clearIfSent(url));
      setCompany(clearIfSent(company));
      await invalidate("boards", "jobs");
    } catch (failure) {
      setError(messageOf(failure));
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
        onChange={(event) => setUrl(event.target.value)}
      />
      <TextField
        label={m.boards.company}
        optional
        autoComplete="off"
        value={company}
        onChange={(event) => setCompany(event.target.value)}
      />
      <Button type="submit" busy={busy} icon="plus">
        {busy ? m.boards.adding : m.boards.add}
      </Button>
    </form>
  );
}

/** The starter list. Each button turns watching on or off. */
export function CatalogPicker() {
  const catalog = useCatalog();
  const boards = useBoards();
  return (
    <Loaded resource={catalog}>
      {(entries) => (
        <Loaded resource={boards}>
          {(watched) => <CatalogList entries={entries} watched={watched} />}
        </Loaded>
      )}
    </Loaded>
  );
}

function CatalogList({ entries, watched }: { entries: CatalogEntry[]; watched: BoardStatus[] }) {
  const keys = new Set(watched.map((board) => board.key));
  // New choices come first. The order is set once, so rows stay put while you press buttons.
  const [ordered] = useState(() =>
    [...entries].sort((a, b) => Number(keys.has(a.board)) - Number(keys.has(b.board))),
  );
  const [word, setWord] = useState("");
  const [field, setField] = useState("");
  const [all, setAll] = useState(false);
  const fields = [...new Set(entries.flatMap((entry) => entry.fields))].sort();
  const wanted = word.trim().toLocaleLowerCase();
  const matches = ordered.filter(
    (entry) =>
      (!field || entry.fields.includes(field)) &&
      `${entry.company} ${entry.fields.join(" ")}`.toLocaleLowerCase().includes(wanted),
  );
  const shown = all ? matches : matches.slice(0, SHOWN_AT_FIRST);

  return (
    <div>
      <div className="mb-4 grid gap-4 sm:grid-cols-[1fr_14rem]">
        <TextField
          label={m.boards.catalogSearch}
          type="search"
          value={word}
          onChange={(event) => setWord(event.target.value)}
        />
        <SelectField
          label={m.boards.catalogField}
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
      <p role="status" className="label-mono mb-3">
        {m.boards.catalogCount(matches.length)}
      </p>
      {matches.length === 0 ? (
        <p className="text-sm text-muted-foreground">{m.boards.catalogNone}</p>
      ) : (
        <ul aria-label={m.boards.catalogTitle} className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          {shown.map((entry) => (
            <CatalogRow key={entry.board} entry={entry} watched={keys.has(entry.board)} />
          ))}
        </ul>
      )}
      {shown.length < matches.length && (
        <Button look="quiet" size="small" className="mt-3" onClick={() => setAll(true)}>
          {m.boards.showAll(matches.length)}
        </Button>
      )}
    </div>
  );
}

function CatalogRow({ entry, watched }: { entry: CatalogEntry; watched: boolean }) {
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
          {entry.fields.join(", ")}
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
