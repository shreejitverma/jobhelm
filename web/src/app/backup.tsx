import { useState } from "react";
import { api, messageOf } from "../api/client.ts";
import type { BackupSummary, RestoreDone } from "../api/types.ts";
import { formatMoment } from "../lib/format.ts";
import { m } from "../messages.ts";
import { ChooseFile } from "../pages/import.tsx";
import { Button, LinkButton } from "../ui/button.tsx";
import { ConfirmDialog, Dialog } from "../ui/dialog.tsx";
import { Note } from "../ui/layout.tsx";

/** Saves everything to one file. The browser keeps it with the other downloads. */
export function SaveBackup() {
  return (
    <LinkButton icon="download" href={api.backupAddress} download>
      {m.backup.save}
    </LinkButton>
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
      {done && (
        // Every page shows old data now, so the way on is a fresh start.
        <Dialog
          title={m.backup.doneTitle}
          onClose={() => window.location.reload()}
          footer={
            <Button look="primary" onClick={() => window.location.reload()}>
              {m.backup.carryOn}
            </Button>
          }
        >
          <p>{holds(done.now)}</p>
          <p className="mt-3 text-sm text-muted-foreground">{m.backup.previous}</p>
          <p className="mt-1 font-mono text-xs break-all">{done.previous}</p>
          <p className="mt-3 text-sm text-muted-foreground">{m.backup.passwords}</p>
        </Dialog>
      )}
    </>
  );
}
