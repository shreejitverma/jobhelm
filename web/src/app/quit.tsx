import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { ApiError, api, messageOf } from "../api/client.ts";
import { m } from "../messages.ts";
import { Button } from "../ui/button.tsx";
import { ConfirmDialog } from "../ui/dialog.tsx";
import { Logo } from "../ui/icons.tsx";
import { useNotify } from "../ui/toast.tsx";

let stopped = false;
const listeners = new Set<() => void>();

function setStopped(next: boolean): void {
  stopped = next;
  for (const listener of listeners) listener();
}

/** True once the user has quit. Nothing on the page can work after that. */
export function useStopped(): boolean {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => stopped,
  );
}

/** For tests only. */
export const resetStopped = () => setStopped(false);

/** JobHelm has no window to close, so this is how to stop it. */
export function QuitButton() {
  const notify = useNotify();
  const [busy, setBusy] = useState(false);
  const [reason, setReason] = useState<string>();
  const quit = async (anyway: boolean) => {
    setBusy(true);
    try {
      await api.quit(anyway);
      setStopped(true);
    } catch (error) {
      if (!anyway && error instanceof ApiError && error.status === 409) setReason(error.message);
      else notify.problem(messageOf(error));
    } finally {
      setBusy(false);
    }
  };
  return (
    <>
      <Button look="quiet" size="small" icon="close" busy={busy} onClick={() => void quit(false)}>
        {m.quit.button}
      </Button>
      {reason && (
        <ConfirmDialog
          title={m.quit.title}
          body={reason}
          confirm={m.quit.anyway}
          cancel={m.quit.wait}
          busy={busy}
          onConfirm={() => void quit(true)}
          onCancel={() => setReason(undefined)}
        />
      )}
    </>
  );
}

/** All there is after quitting: that it worked, and the way back. */
export function Stopped() {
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
      <p className="mt-3 text-muted-foreground">{m.quit.saved}</p>
      <h2 className="mt-8 font-bold">{m.quit.againTitle}</h2>
      <p className="mt-1 text-muted-foreground">{m.quit.again}</p>
    </main>
  );
}
