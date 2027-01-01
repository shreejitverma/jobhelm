import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { api, isConflict, messageOf } from "../api/client.ts";
import { forgetAll, hasUnsaved } from "../lib/kept.ts";
import { m } from "../messages.ts";
import { Button } from "../ui/button.tsx";
import { ConfirmDialog } from "../ui/dialog.tsx";
import { Logo } from "../ui/icons.tsx";
import { useNotify } from "../ui/toast.tsx";

/** What became of the page's own text when JobHelm stopped. */
type Ending = "saved" | "typed text lost";
let stopped: Ending | null = null;
const listeners = new Set<() => void>();

function setStopped(next: Ending | null): void {
  stopped = next;
  for (const listener of listeners) listener();
}

/** Set once the user has quit. Nothing on the page can work after that. */
export function useStopped(): Ending | null {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => stopped,
  );
}

/** For tests only. */
export const resetStopped = () => setStopped(null);

/** JobHelm has no window to close, so this is how to stop it. */
export function QuitButton() {
  const notify = useNotify();
  const [busy, setBusy] = useState(false);
  const [reason, setReason] = useState<string>();
  const [asked, setAsked] = useState<"typed" | "reading">();
  const ask = () => {
    if (!hasUnsaved()) {
      void quit(false);
      return;
    }
    setReason(m.quit.unsaved);
    setAsked("typed");
  };
  const quit = async (anyway: boolean) => {
    setBusy(true);
    try {
      await api.quit(anyway);
      const ending = hasUnsaved() ? "typed text lost" : "saved";
      // Nothing can be saved now, so the browser must not ask when the tab is closed.
      forgetAll();
      setStopped(ending);
    } catch (error) {
      if (!anyway && isConflict(error)) {
        setReason(messageOf(error));
        setAsked("reading");
      } else {
        setReason(undefined);
        notify.problem(messageOf(error));
      }
    } finally {
      setBusy(false);
    }
  };
  return (
    <>
      <Button look="quiet" size="small" icon="close" busy={busy} onClick={ask}>
        {m.quit.button}
      </Button>
      {reason && (
        <ConfirmDialog
          title={m.quit.title}
          body={reason}
          confirm={m.quit.anyway}
          cancel={m.quit.wait}
          busy={busy}
          onConfirm={() => void quit(asked === "reading")}
          onCancel={() => setReason(undefined)}
        />
      )}
    </>
  );
}

/** All there is after quitting: that it worked, and the way back. */
export function Stopped({ ending }: { ending: Ending }) {
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => {
    document.title = m.app.title(m.quit.stopped);
    heading.current?.focus();
  }, []);
  return (
    <main className="mx-auto flex min-h-dvh max-w-xl flex-col justify-center px-6 py-16">
      <Logo />
      <h1
        ref={heading}
        tabIndex={-1}
        className="mt-6 text-3xl font-bold tracking-tight outline-none"
      >
        {m.quit.stopped}
      </h1>
      <p className="mt-3 text-muted-foreground">
        {ending === "saved" ? m.quit.saved : m.quit.savedNotTyped}
      </p>
      <h2 className="mt-8 font-bold">{m.quit.againTitle}</h2>
      <p className="mt-1 text-muted-foreground">{m.quit.again}</p>
    </main>
  );
}
