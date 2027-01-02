import { useEffect, useRef } from "react";
import { reloadOld } from "../api/store.ts";
import { onReturn, useClock } from "../lib/clock.ts";
import { today } from "../lib/format.ts";
import { usePreferences } from "../lib/preferences.ts";
import { navigate, type PageName, useRoute } from "../lib/router.ts";
import { m } from "../messages.ts";
import { CvPage } from "../pages/cv.tsx";
import { ImportPage } from "../pages/import.tsx";
import { InboxPage } from "../pages/inbox.tsx";
import { InsightsPage } from "../pages/insights.tsx";
import { JobsPage } from "../pages/jobs.tsx";
import { PeoplePage } from "../pages/people.tsx";
import { PipelinePage } from "../pages/pipeline.tsx";
import { SettingsPage } from "../pages/settings.tsx";
import { SetupPage } from "../pages/setup.tsx";
import { TodayPage } from "../pages/today.tsx";
import { ToastProvider } from "../ui/toast.tsx";
import { RestoreResult } from "./backup.tsx";
import { useApplications, useBoards } from "./data.ts";
import { PanelProvider } from "./panels.tsx";
import { Stopped, useStopped } from "./quit.tsx";
import { RefreshProvider } from "./refresh.tsx";
import { Shell } from "./shell.tsx";

const PAGE_CONTENT: Record<Exclude<PageName, "setup">, () => React.ReactNode> = {
  today: TodayPage,
  jobs: JobsPage,
  pipeline: PipelinePage,
  inbox: InboxPage,
  cv: CvPage,
  people: PeoplePage,
  import: ImportPage,
  insights: InsightsPage,
  settings: SettingsPage,
};

export function App() {
  const stopped = useStopped();
  if (stopped) return <Stopped ending={stopped} />;
  return (
    <ToastProvider>
      <RefreshProvider>
        <PanelProvider>
          <Pages />
          <RestoreResult />
        </PanelProvider>
      </RefreshProvider>
    </ToastProvider>
  );
}

function Pages() {
  const { page } = useRoute();
  useFirstVisit();
  useClock();
  useEffect(() => onReturn(reloadOld), []);
  const day = today();
  const loadedOn = useRef(day);
  useEffect(() => {
    // What is due, and what has gone quiet, depends on the day.
    if (loadedOn.current !== day) reloadOld();
    loadedOn.current = day;
  }, [day]);
  useEffect(() => {
    if (page === "setup") document.title = m.app.title(m.pages.setup);
  }, [page]);
  if (page === "setup") return <SetupPage />;
  const Content = PAGE_CONTENT[page];
  return (
    <Shell page={page}>
      <Content />
    </Shell>
  );
}

/** Opens the guided setup once, and only when there is nothing in JobHelm yet. */
function useFirstVisit(): void {
  const { setupDone } = usePreferences();
  const boards = useBoards().data;
  const applications = useApplications().data;
  const fresh = !setupDone && boards?.length === 0 && applications?.length === 0;
  const { page } = useRoute();
  useEffect(() => {
    // Only from the start page, so a link to any other page still works.
    if (fresh && page === "today") navigate("setup", {}, true);
  }, [fresh, page]);
}
