import { type ReactNode, useEffect, useId, useRef } from "react";
import { m } from "../messages.ts";
import { Button, IconButton } from "./button.tsx";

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
  const ref = useRef<HTMLDialogElement>(null);
  const titleId = useId();

  useEffect(() => {
    const dialog = ref.current;
    if (!dialog) return;
    dialog.showModal();
    return () => dialog.close();
  }, []);

  const shape = side
    ? "panel-right my-0 mr-0 ml-auto h-dvh max-h-dvh w-full max-w-xl border-l"
    : "m-auto max-h-[calc(100dvh-2rem)] w-[calc(100%-2rem)] max-w-lg rounded-card border";

  return (
    <dialog
      ref={ref}
      aria-labelledby={titleId}
      // Escape and a click outside both ask to close. The owner decides, so nothing unsaved is lost.
      {...{ closedby: "any" }}
      onCancel={(event) => {
        if (event.target !== event.currentTarget) return;
        event.preventDefault();
        onClose();
      }}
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

/** Asks before something that cannot be undone. Focus starts on the safe answer. */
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
  const ref = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  const bodyId = useId();

  useEffect(() => {
    const dialog = ref.current;
    if (!dialog) return;
    dialog.showModal();
    return () => dialog.close();
  }, []);

  return (
    <dialog
      ref={ref}
      role="alertdialog"
      aria-labelledby={titleId}
      aria-describedby={bodyId}
      onCancel={(event) => {
        event.preventDefault();
        event.stopPropagation();
        onCancel();
      }}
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
        <Button onClick={onCancel}>{cancel}</Button>
        <Button look="danger" busy={busy} onClick={onConfirm}>
          {confirm}
        </Button>
      </div>
    </dialog>
  );
}
