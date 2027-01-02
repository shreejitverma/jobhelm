import {
  type KeyboardEvent,
  type MouseEvent,
  type ReactNode,
  type SyntheticEvent,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  useSyncExternalStore,
} from "react";
import { useAskBeforeClosing } from "../lib/kept.ts";
import { href, navigate, type PageName, type Params } from "../lib/router.ts";
import { m } from "../messages.ts";
import { Button, IconButton } from "./button.tsx";

/** The dialogs that are open, the topmost last. */
let open: HTMLDialogElement[] = [];
const listeners = new Set<() => void>();

function setOpen(next: HTMLDialogElement[]): void {
  open = next;
  for (const listener of listeners) listener();
}

/**
 * The dialogs that are open, the one in front of everything last. The browser lets nobody reach what
 * is outside that one, so a message that has to be read or answered belongs inside.
 */
export function useOpenDialogs(): readonly HTMLDialogElement[] {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => open,
  );
}

/**
 * Opens the browser's own dialog, and turns every way to close it into a question to its owner,
 * so nothing unsaved is lost. Escape is handled as a key: after two presses in a row, Chrome closes
 * a dialog without asking. If the browser closes it all the same, it opens again.
 */
function useModal(onClose: () => void) {
  const ref = useRef<HTMLDialogElement>(null);
  // A layout effect, because its cleanup runs while the dialog is still on the page.
  // The browser gives the focus back only then.
  useLayoutEffect(() => {
    const dialog = ref.current;
    if (!dialog) return;
    dialog.showModal();
    setOpen([...open, dialog]);
    return () => {
      setOpen(open.filter((each) => each !== dialog));
      // A question on top leaves together with its form. While it is open, nothing behind it can
      // take the focus, so it closes first.
      for (const question of dialog.querySelectorAll("dialog")) question.close();
      dialog.close();
    };
  }, []);
  const isOwn = (event: SyntheticEvent) => event.target === event.currentTarget;
  return {
    ref,
    onKeyDown: (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.nativeEvent.isComposing || event.defaultPrevented) return;
      event.preventDefault();
      event.stopPropagation();
      onClose();
    },
    onCancel: (event: SyntheticEvent) => {
      if (!isOwn(event) || !event.cancelable) return;
      event.preventDefault();
      onClose();
    },
    onClose: (event: SyntheticEvent) => {
      // The event comes late: by then the dialog can be open again.
      if (!isOwn(event) || !ref.current || ref.current.open) return;
      ref.current.showModal();
      onClose();
    },
  };
}

/**
 * A modal built on the browser's own dialog, which keeps focus inside and gives it back after.
 * `side` shows it as a panel on the right; on a phone both kinds fill the width.
 */
export function Dialog({
  title,
  onClose,
  children,
  footer,
  side = false,
  subtitle,
}: {
  title: string;
  onClose: () => void;
  children: ReactNode;
  footer?: ReactNode;
  side?: boolean;
  subtitle?: ReactNode;
}) {
  const modal = useModal(onClose);
  const titleId = useId();

  const shape = side
    ? "panel-right my-0 mr-0 ml-auto h-dvh max-h-dvh w-full max-w-xl border-l"
    : "m-auto max-h-[calc(100dvh-2rem)] w-[calc(100%-2rem)] max-w-lg rounded-card border";

  return (
    <dialog
      {...modal}
      // A click outside asks to close, too.
      closedby="any"
      aria-labelledby={titleId}
      className={`bg-card p-0 text-foreground ${shape}`}
    >
      <div className={`flex flex-col ${side ? "h-full" : "max-h-[calc(100dvh-2rem)]"}`}>
        <div className="flex items-start justify-between gap-4 border-b px-5 py-4 sm:px-6">
          <div className="min-w-0 pt-1.5">
            <h2 id={titleId} className="text-lg font-bold tracking-tight">
              {title}
            </h2>
            {subtitle}
          </div>
          <IconButton icon="close" label={m.common.close} onClick={onClose} className="-mr-2" />
        </div>
        <div className="min-h-0 flex-1 overflow-y-auto px-5 py-5 sm:px-6">{children}</div>
        {footer && (
          <div className="flex flex-wrap items-center justify-end gap-3 border-t px-5 py-4 sm:px-6">
            {footer}
          </div>
        )}
      </div>
    </dialog>
  );
}

/**
 * Asks before something that cannot be undone. Focus starts on the safe answer. Once it has begun,
 * the question stays until it is done, because closing it would not stop it.
 */
export function ConfirmDialog({
  title,
  body,
  confirm,
  cancel = m.common.cancel,
  busy = false,
  error,
  onConfirm,
  onCancel,
}: {
  title: string;
  body: string;
  confirm: string;
  cancel?: string;
  busy?: boolean;
  error?: string | undefined;
  onConfirm: () => void;
  onCancel: () => void;
}) {
  const leave = () => {
    if (!busy) onCancel();
  };
  const modal = useModal(leave);
  const titleId = useId();
  const bodyId = useId();

  return (
    <dialog
      {...modal}
      role="alertdialog"
      aria-labelledby={titleId}
      aria-describedby={bodyId}
      className="m-auto w-[calc(100%-2rem)] max-w-md rounded-card border bg-card p-6 text-foreground"
    >
      <h2 id={titleId} className="text-lg font-bold tracking-tight">
        {title}
      </h2>
      <p id={bodyId} className="mt-2 text-sm leading-relaxed text-muted-foreground">
        {body}
      </p>
      {error && (
        <p role="alert" className="mt-3 text-sm text-bad">
          {error}
        </p>
      )}
      <div className="mt-6 flex flex-wrap justify-end gap-3">
        <Button aria-disabled={busy || undefined} onClick={leave}>
          {cancel}
        </Button>
        <Button look="danger" busy={busy} onClick={onConfirm}>
          {confirm}
        </Button>
      </div>
    </dialog>
  );
}

type OpenForm = { hasChanges: () => boolean; close: () => void; ask: (go: () => void) => void };
/** The forms in open dialogs, the topmost last. */
const openForms = new Map<symbol, OpenForm>();

/**
 * Runs something that closes or replaces the open form and did not come from it, such as the button
 * of a message. So each form with unsaved text asks its usual question first.
 */
export function runPastForms(run: () => void, passed: readonly OpenForm[] = []): void {
  const form = [...openForms.values()]
    .reverse()
    .find((each) => !passed.includes(each) && each.hasChanges());
  if (!form) {
    run();
    return;
  }
  form.ask(() => {
    form.close();
    runPastForms(run, [...passed, form]);
  });
}

/**
 * Asks before typed text is lost, whichever way out of a form is taken. A form `inPage` keeps its
 * text when another page opens, so only its own buttons ask.
 */
export function useUnsaved(changed: boolean, close: () => void, inPage = false) {
  const [next, setNext] = useState<() => void>();
  useAskBeforeClosing(changed);
  // A date that is half filled in is known only to its field.
  const hasHalfDate = () =>
    [...document.querySelectorAll<HTMLInputElement>("dialog[open] input[type=date]")].some(
      (field) => field.validity.badInput,
    );
  const hasChanges = () => changed || hasHalfDate();
  const leave = (go: () => void) => (hasChanges() ? setNext(() => go) : go());
  const latest = useRef({ hasChanges, close });
  useLayoutEffect(() => {
    latest.current = { hasChanges, close };
  });
  useLayoutEffect(() => {
    if (inPage) return undefined;
    const form = Symbol("form");
    openForms.set(form, {
      hasChanges: () => latest.current.hasChanges(),
      close: () => latest.current.close(),
      ask: (go) => setNext(() => go),
    });
    return () => {
      openForms.delete(form);
    };
  }, [inPage]);
  return {
    close: () => leave(close),
    /** What a link to another page needs. One that opens in a new tab leaves the form alone. */
    link: (page: PageName, params: Params) => ({
      href: href(page, params),
      onClick: (event: MouseEvent) => {
        if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
        event.preventDefault();
        leave(() => {
          close();
          navigate(page, params);
        });
      },
    }),
    question: next && (
      <ConfirmDialog
        title={m.application.discardTitle}
        body={m.application.discardBody}
        confirm={m.application.discard}
        cancel={m.application.keepEditing}
        onConfirm={() => {
          setNext(undefined);
          next();
        }}
        onCancel={() => setNext(undefined)}
      />
    ),
  };
}
