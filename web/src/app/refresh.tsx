import { createContext, type ReactNode, useContext, useEffect, useMemo, useRef } from "react";
import { api, messageOf } from "../api/client.ts";
import { invalidate, setResource, useResource } from "../api/store.ts";
import type { RefreshStatus } from "../api/types.ts";
import { navigate } from "../lib/router.ts";
import { m } from "../messages.ts";
import { Button } from "../ui/button.tsx";
import { useNotify } from "../ui/toast.tsx";

type Refresh = { status: RefreshStatus | undefined; start: () => Promise<void> };
const Context = createContext<Refresh | null>(null);
const POLL_MS = 1_000;

/** Follows a read of the job boards, wherever it was started, and refreshes the page when it ends. */
export function RefreshProvider({ children }: { children: ReactNode }) {
  const notify = useNotify();
  const { data: status, loading, error, reload } = useResource("refresh", api.refreshStatus);
  const watching = useRef(false);

  // biome-ignore lint/correctness/useExhaustiveDependencies: a new error also needs a new timer
  useEffect(() => {
    if (!status || loading) return undefined;
    if (status.running) {
      watching.current = true;
      const timer = setTimeout(reload, POLL_MS);
      return () => clearTimeout(timer);
    }
    if (!watching.current) return undefined;
    watching.current = false;
    if (status.total === 0) return undefined;
    void invalidate("jobs", "boards", "overview");
    if (status.failures.length > 0) {
      notify.problem(m.refresh.finishedWithFailures(status.failures.length), {
        label: m.refresh.seeWhy,
        leavesForm: true,
        run: () => navigate("settings", { section: "boards" }),
      });
    } else if (status.skipped === status.total) {
      notify.say(m.refresh.tooSoon);
    } else {
      notify.say(m.refresh.finished(status.added));
    }
    return undefined;
  }, [status, loading, error, reload, notify]);

  const value = useMemo<Refresh>(
    () => ({
      status,
      start: async () => {
        try {
          const started = await api.startRefresh();
          if (started.total === 0) {
            notify.say(m.refresh.noBoards, {
              label: m.jobs.chooseBoards,
              leavesForm: true,
              run: () => navigate("settings", { section: "boards" }),
            });
            return;
          }
          watching.current = true;
          notify.say(m.refresh.started);
          setResource("refresh", started);
        } catch (failure) {
          notify.problem(messageOf(failure));
        }
      },
    }),
    [status, notify],
  );

  return <Context value={value}>{children}</Context>;
}

export function useRefresh(): Refresh {
  const refresh = useContext(Context);
  if (!refresh) throw new Error("useRefresh needs a RefreshProvider");
  return refresh;
}

export function RefreshButton() {
  const { status, start } = useRefresh();
  return status?.running ? (
    <Button busy className="tabular-nums">
      {m.refresh.running(status.done, status.total)}
    </Button>
  ) : (
    <Button icon="refresh" onClick={() => void start()}>
      {m.refresh.button}
    </Button>
  );
}
