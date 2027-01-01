import { useState } from "react";
import { api, messageOf } from "../api/client.ts";
import { invalidate } from "../api/store.ts";
import { formatAgo } from "../lib/format.ts";
import { href, navigate } from "../lib/router.ts";
import { m } from "../messages.ts";
import { Button, LinkButton } from "../ui/button.tsx";
import { useNotify } from "../ui/toast.tsx";
import { useLastImport } from "./data.ts";

/** Everything that depends on the applications an import adds or takes away. */
export const importChanged = () =>
  invalidate("applications", "overview", "history", "suggestions", "import", "people", "jobs");

/** Takes back a whole import, and says what was kept because the user had worked on it. */
export function useUndoImport() {
  const notify = useNotify();
  const [busy, setBusy] = useState(false);
  const undo = async (id: number) => {
    setBusy(true);
    try {
      const { removed, kept } = await api.undoImport(id);
      notify.say(m.importing.undone(removed, kept));
      navigate("settings", { section: "data" });
      await importChanged();
    } catch (error) {
      notify.problem(messageOf(error));
    } finally {
      setBusy(false);
    }
  };
  return { undo, busy };
}

/** The way to the import, and back from the last one. */
export function ImportLinks() {
  const last = useLastImport().data;
  const { undo, busy } = useUndoImport();
  return (
    <>
      <LinkButton icon="upload" href={href("import")}>
        {m.importing.start}
      </LinkButton>
      {last && (
        <div className="mt-5 flex flex-wrap items-center justify-between gap-3 border-t pt-4">
          <p className="min-w-0 text-sm break-words">
            {m.importing.last(last.file_name, last.applications, formatAgo(last.at))}
          </p>
          <Button size="small" busy={busy} onClick={() => void undo(last.id)}>
            {m.importing.undoLast}
          </Button>
        </div>
      )}
    </>
  );
}
