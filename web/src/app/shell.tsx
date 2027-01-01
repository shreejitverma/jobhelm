import {
  Component,
  type ReactNode,
  useLayoutEffect,
  useRef,
  useState,
  useSyncExternalStore,
} from "react";
import { retryFailed, useReachable } from "../api/store.ts";
import { setPreference, usePreferences } from "../lib/preferences.ts";
import { href, PAGES, type PageName } from "../lib/router.ts";
import { m } from "../messages.ts";
import { Button, IconButton } from "../ui/button.tsx";
import { Dialog } from "../ui/dialog.tsx";
import { Icon, type IconName, Logo } from "../ui/icons.tsx";
import { usePeople, useSuggestions } from "./data.ts";

// On a phone the first four get a place in the bottom bar, and the rest sit behind More.
const IN_BAR = 4;

/** The pages in the menus. People joins them once there is someone to show. */
function usePages(current: PageName): readonly PageName[] {
  const { data, error } = usePeople();
  // When they did not load, the page is where the reason can be seen.
  const shown = (data?.length ?? 0) > 0 || error !== undefined || current === "people";
  return PAGES.filter((name) => name !== "people" || shown);
}

export function Shell({ page, children }: { page: PageName; children: ReactNode }) {
  const waiting = useSuggestions().data?.length ?? 0;
  const pages = usePages(page);
  const main = useRef<HTMLElement>(null);
  const firstPage = useRef(true);

  // Before the effects of the page itself, so that an email or a job it opens can take the focus.
  useLayoutEffect(() => {
    document.title = m.app.title(m.pages[page]);
    if (firstPage.current) {
      firstPage.current = false;
      return;
    }
    // A new page starts at the top, and a screen reader reads from its start.
    window.scrollTo(0, 0);
    main.current?.focus({ preventScroll: true });
  }, [page]);

  return (
    <>
      <button
        type="button"
        onClick={() => main.current?.focus()}
        className="fixed top-2 left-2 z-50 -translate-y-20 rounded-card bg-accent px-4 py-2 font-semibold text-accent-foreground focus:translate-y-0"
      >
        {m.app.skip}
      </button>
      <header className="sticky top-0 z-30 border-b bg-background/90 backdrop-blur-md">
        <div className="mx-auto flex h-16 max-w-[84rem] items-center gap-8 px-4 sm:px-8">
          <a
            href={href("today")}
            aria-label={m.app.home}
            className="flex items-center gap-2.5 rounded-card font-mono text-lg font-bold tracking-tighter"
          >
            <Logo />
            <span>
              <span className="text-accent">Job</span>
              <span className="text-muted-foreground">Helm</span>
            </span>
          </a>
          <nav aria-label={m.app.mainNav} className="hidden flex-1 nav:block">
            <ul className="flex items-center gap-1">
              {pages.map((name) => (
                <li key={name}>
                  <a
                    href={href(name)}
                    aria-current={name === page ? "page" : undefined}
                    className="relative flex h-10 items-center gap-2 rounded-card px-3 text-sm font-medium text-muted-foreground transition-colors hover:text-foreground aria-[current=page]:text-accent aria-[current=page]:after:absolute aria-[current=page]:after:inset-x-3 aria-[current=page]:after:-bottom-[13px] aria-[current=page]:after:h-0.5 aria-[current=page]:after:bg-accent"
                  >
                    {m.pages[name]}
                    {name === "inbox" && <WaitingCount count={waiting} />}
                  </a>
                </li>
              ))}
            </ul>
          </nav>
          <div className="ml-auto">
            <ThemeToggle />
          </div>
        </div>
      </header>
      <ConnectionNotice />
      <main
        ref={main}
        id="main"
        tabIndex={-1}
        className="mx-auto max-w-[84rem] px-4 pt-8 pb-32 outline-none sm:px-8 sm:pt-10 nav:pb-20"
      >
        <PageBoundary key={page}>{children}</PageBoundary>
      </main>
      <BottomBar page={page} pages={pages} waiting={waiting} />
    </>
  );
}

function WaitingCount({ count }: { count: number }) {
  if (count === 0) return null;
  return (
    <span className="rounded bg-accent px-1.5 font-mono text-[0.6875rem] leading-4 font-bold text-accent-foreground">
      <span aria-hidden="true">{count}</span>
      <span className="sr-only">{m.app.waiting(count)}</span>
    </span>
  );
}

function BottomBar({
  page,
  pages,
  waiting,
}: {
  page: PageName;
  pages: readonly PageName[];
  waiting: number;
}) {
  const [more, setMore] = useState(false);
  const inMore = !pages.slice(0, IN_BAR).includes(page);
  const item =
    "relative flex h-16 w-full flex-col items-center justify-center gap-1 text-[0.6875rem] font-medium text-muted-foreground aria-[current=page]:text-accent";
  return (
    <nav
      aria-label={m.app.mainNav}
      className="fixed inset-x-0 bottom-0 z-30 border-t bg-background pb-[env(safe-area-inset-bottom)] nav:hidden"
    >
      <ul className="grid grid-cols-5">
        {pages.slice(0, IN_BAR).map((name) => (
          <li key={name}>
            <a href={href(name)} aria-current={name === page ? "page" : undefined} className={item}>
              <Icon name={name as IconName} className="size-5" />
              {m.pages[name]}
              {name === "inbox" && (
                <span className="absolute top-2 left-1/2 ml-2">
                  <WaitingCount count={waiting} />
                </span>
              )}
            </a>
          </li>
        ))}
        <li>
          <button
            type="button"
            aria-haspopup="dialog"
            aria-current={inMore ? "page" : undefined}
            className={item}
            onClick={() => setMore(true)}
          >
            <Icon name="more" className="size-5" />
            {/* A page without a place in the menus can have a long name. */}
            {inMore && pages.includes(page) ? m.pages[page] : m.app.more}
          </button>
        </li>
      </ul>
      {more && (
        <Dialog title={m.app.moreTitle} onClose={() => setMore(false)}>
          <ul className="space-y-2">
            {pages.slice(IN_BAR).map((name) => (
              <li key={name}>
                <a
                  href={href(name)}
                  aria-current={name === page ? "page" : undefined}
                  onClick={() => setMore(false)}
                  className="flex min-h-12 items-center gap-3 rounded-card border px-4 font-medium aria-[current=page]:border-accent aria-[current=page]:text-accent"
                >
                  <Icon name={name as IconName} className="size-5" />
                  {m.pages[name]}
                </a>
              </li>
            ))}
          </ul>
        </Dialog>
      )}
    </nav>
  );
}

function ThemeToggle() {
  const { theme } = usePreferences();
  const systemLight = useSyncExternalStore(
    (listener) => {
      const query = window.matchMedia("(prefers-color-scheme: light)");
      query.addEventListener("change", listener);
      return () => query.removeEventListener("change", listener);
    },
    () => window.matchMedia("(prefers-color-scheme: light)").matches,
  );
  const light = theme === "light" || (theme === "system" && systemLight);
  return (
    <IconButton
      icon={light ? "moon" : "sun"}
      label={light ? m.theme.toDark : m.theme.toLight}
      onClick={() => setPreference("theme", light ? "dark" : "light")}
      className="border"
    />
  );
}

/** JobHelm runs on this computer, so no internet and no JobHelm are two different problems. */
function ConnectionNotice() {
  const reachable = useReachable();
  const online = useSyncExternalStore(
    (listener) => {
      window.addEventListener("online", listener);
      window.addEventListener("offline", listener);
      return () => {
        window.removeEventListener("online", listener);
        window.removeEventListener("offline", listener);
      };
    },
    () => navigator.onLine,
  );
  return (
    <div role="status">
      {(!reachable || !online) && (
        <div className="border-b border-warn/40 bg-warn/10">
          <div className="mx-auto flex max-w-[84rem] flex-wrap items-center gap-x-4 gap-y-2 px-4 py-2 text-sm sm:px-8">
            <Icon name="warning" className="size-4 text-warn" />
            <p className="min-w-0 flex-1 basis-56">
              {reachable ? m.app.offline : m.app.unreachable}
            </p>
            {!reachable && (
              <Button size="small" icon="refresh" onClick={() => void retryFailed()}>
                {m.common.retry}
              </Button>
            )}
          </div>
        </div>
      )}
    </div>
  );
}

/** Keeps one broken page from taking the whole app with it. */
class PageBoundary extends Component<{ children: ReactNode }, { failed: boolean }> {
  override state = { failed: false };

  static getDerivedStateFromError() {
    return { failed: true };
  }

  override render() {
    if (!this.state.failed) return this.props.children;
    return (
      <div role="alert" className="py-16 text-center">
        <h1 className="text-2xl font-bold">{m.app.crashTitle}</h1>
        <p className="mt-2 mb-6 text-muted-foreground">{m.app.crashBody}</p>
        <Button look="primary" onClick={() => window.location.reload()}>
          {m.app.reload}
        </Button>
      </div>
    );
  }
}
