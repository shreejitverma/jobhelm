import { useState } from "react";
import { api, messageOf } from "../api/client.ts";
import type { BackupSummary, RestoreDone } from "../api/types.ts";
import { formatMoment, today } from "../lib/format.ts";
import { href, navigate } from "../lib/router.ts";
import { saveFile } from "../lib/save-file.ts";
import { m } from "../messages.ts";
import { ChooseFile } from "../pages/import.tsx";
import { Button, LinkButton } from "../ui/button.tsx";
import { ConfirmDialog, Dialog } from "../ui/dialog.tsx";
import { LeftBehind, Note } from "../ui/layout.tsx";
import { useNotify } from "../ui/toast.tsx";
import { useAi, useMail } from "./data.ts";

/** Saves everything to one file, and shows that it is busy, since much data takes a moment. */
export function SaveBackup() {
  const notify = useNotify();
  const [busy, setBusy] = useState(false);
  const save = async () => {
    setBusy(true);
    try {
      saveFile(await api.backup(), m.backup.fileName(today()));
      notify.say(m.backup.saved);
    } catch (error) {
      notify.problem(messageOf(error));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Button icon="download" busy={busy} onClick={() => void save()}>
      {busy ? m.backup.saving : m.backup.save}
    </Button>
  );
}

/** What a restored backup could not bring, until it is connected again. */
export function Reconnect({ again }: { again: string | null }) {
  const mail = useMail().data;
  const ai = useAi().data;
  const missing = [
    mail?.accounts.length === 0 && ("mail" as const),
    ai?.provider === null && ("ai" as const),
  ].filter((each) => each !== false && (again ?? "").split(",").includes(each));
  if (missing.length === 0) return null;
  return (
    <section aria-label={m.backup.reconnectTitle}>
      <Note tone="info" icon="lock" title={m.backup.reconnectTitle}>
        {m.backup.reconnectNote}
        <span className="mt-3 flex flex-wrap gap-3">
          {missing.map((each) => (
            <LinkButton
              key={String(each)}
              size="small"
              href={href("settings", { section: String(each), again })}
            >
              {m.settings.sections[each === "mail" ? "mail" : "ai"]}
            </LinkButton>
          ))}
        </span>
      </Note>
    </section>
  );
}

/** The end of a restore: what is back, what has to be connected again, and why. */
function Restored({ done }: { done: RestoreDone }) {
  // Every page shows old data now, so each way on is a fresh start.
  const carryOn = (section?: "mail" | "ai") => {
    if (section) {
      const again = [done.reconnect_mail.length > 0 && "mail", done.reconnect_ai && "ai"];
      navigate("settings", { section, again: again.filter(Boolean).join(",") });
    }
    window.location.reload();
  };
  const rows = [
    ...done.reconnect_mail.map((name) => ({ name, section: "mail" as const })),
    ...(done.reconnect_ai ? [{ name: m.backup.ai, section: "ai" as const }] : []),
  ];
  return (
    <Dialog
      title={m.backup.doneTitle}
      onClose={() => carryOn()}
      footer={
        <Button look={rows.length > 0 ? "secondary" : "primary"} onClick={() => carryOn()}>
          {m.backup.carryOn}
        </Button>
      }
    >
      <p>{holds(done.now)}</p>
      {done.warning && (
        <div className="mt-4">
          <LeftBehind warning={done.warning} />
        </div>
      )}
      {rows.length > 0 && (
        <section aria-label={m.backup.reconnectTitle} className="mt-5">
          <h3 className="font-bold">{m.backup.reconnectTitle}</h3>
          <p className="mt-1 text-sm leading-relaxed text-muted-foreground">
            {m.backup.reconnectWhy}
          </p>
          <ul className="mt-3 divide-y rounded-card border">
            {rows.map(({ name, section }) => (
              <li key={name} className="flex items-center gap-3 px-4 py-2.5">
                <span className="min-w-0 flex-1 text-sm font-medium break-words">{name}</span>
                <Button
                  size="small"
                  aria-label={m.backup.connectLabel(name)}
                  onClick={() => carryOn(section)}
                >
                  {m.backup.connect}
                </Button>
              </li>
            ))}
          </ul>
        </section>
      )}
      <p className="mt-5 text-sm text-muted-foreground">{m.backup.previous}</p>
      <p className="mt-1 font-mono text-xs break-all">{done.previous}</p>
    </Dialog>
  );
}

const holds = (summary: BackupSummary) =>
  m.backup.holds(
    m.backup.applications(summary.applications),
    m.backup.jobs(summary.jobs),
    m.backup.people(summary.people),
  );

/** Goes back to a backup: first it is checked and described, then the user decides. */
export function RestoreBackup() {
  const [file, setFile] = useState<File>();
  const [summary, setSummary] = useState<BackupSummary>();
  const [done, setDone] = useState<RestoreDone>();
  const [failure, setFailure] = useState<string>();
  const [busy, setBusy] = useState(false);

  const check = async (chosen: File | undefined) => {
    if (!chosen) return;
    setBusy(true);
    setFailure(undefined);
    try {
      setSummary(await api.checkBackup(chosen));
      setFile(chosen);
    } catch (error) {
      setFailure(messageOf(error));
    } finally {
      setBusy(false);
    }
  };

  const restore = async () => {
    if (!file) return;
    setBusy(true);
    setFailure(undefined);
    try {
      setDone(await api.restore(file));
      setSummary(undefined);
    } catch (error) {
      setFailure(messageOf(error));
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <ChooseFile
        label={m.backup.chooseFile}
        accept=".db"
        busy={busy && !summary}
        onFile={(chosen) => void check(chosen)}
      />
      {failure && !summary && (
        <div className="mt-4">
          <Note tone="bad" alert>
            {failure}
          </Note>
        </div>
      )}
      {summary && (
        <ConfirmDialog
          title={m.backup.confirmTitle}
          body={`${holds(summary)} ${
            summary.last_change ? `${m.backup.lastChange(formatMoment(summary.last_change))} ` : ""
          }${m.backup.confirmBody}`}
          confirm={m.backup.restore}
          busy={busy}
          error={failure}
          onConfirm={() => void restore()}
          onCancel={() => setSummary(undefined)}
        />
      )}
      {done && <Restored done={done} />}
    </>
  );
}
