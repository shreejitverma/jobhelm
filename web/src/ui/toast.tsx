import {
  createContext,
  type ReactNode,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { createPortal } from "react-dom";
import { m } from "../messages.ts";
import { Button, IconButton } from "./button.tsx";
import { runPastForms, useOpenDialogs } from "./dialog.tsx";
import { Icon } from "./icons.tsx";

type Action = {
  label: string;
  run: () => void;
  /** It closes or replaces a form that is open, which may have unsaved text. */
  leavesForm?: boolean;
};
type Toast = { id: number; text: string; tone: "info" | "bad"; action: Action | undefined };
type Notify = {
  say: (text: string, action?: Action) => void;
  /** Problems stay until they are closed, so nobody misses one. */
  problem: (text: string, action?: Action) => void;
};

const Context = createContext<Notify | null>(null);
const SHOWN_FOR_MS = 5_000;
// Long enough to read, decide, and reach Undo.
const SHOWN_WITH_ACTION_MS = 12_000;
const FILLED_AFTER_MS = 100;

export function ToastProvider({ children }: { children: ReactNode }) {
  const [toasts, setToasts] = useState<Toast[]>([]);
  const nextId = useRef(1);

  const remove = useCallback((id: number) => {
    setToasts((all) => all.filter((toast) => toast.id !== id));
  }, []);

  const notify = useMemo<Notify>(() => {
    const add = (tone: Toast["tone"], text: string, action?: Action) => {
      const id = nextId.current++;
      setToasts((all) => {
        const last = all.length - 1;
        const kept = all.filter((toast, at) =>
          toast.tone === "bad" ? tone !== "bad" || toast.text !== text : at === last,
        );
        return [...kept, { id, text, tone, action }];
      });
    };
    return {
      say: (text, action) => add("info", text, action),
      problem: (text, action) => add("bad", text, action),
    };
  }, []);

  const dialogs = useOpenDialogs();
  // The message that the pointer or the keyboard is on.
  const [held, setHeld] = useState<number | null>(null);
  const cards = toasts.map((toast) => (
    <ToastCard
      key={toast.id}
      toast={toast}
      onHold={(isHeld) => setHeld(isHeld ? toast.id : null)}
      onDone={() => remove(toast.id)}
    />
  ));
  return (
    <Context value={notify}>
      {children}
      {toasts.map((toast) => (
        <Clock key={toast.id} toast={toast} held={held === toast.id} onDone={remove} />
      ))}
      <Area>{dialogs.length === 0 && cards}</Area>
      {dialogs.map((dialog, at) =>
        createPortal(
          <DialogArea>{at === dialogs.length - 1 && cards}</DialogArea>,
          dialog,
          String(at),
        ),
      )}
    </Context>
  );
}

/** Screen readers hear a message only when it arrives in an area that was there before it. */
function Area({ children }: { children: ReactNode }) {
  return (
    <div
      role="status"
      aria-live="polite"
      className="pointer-events-none fixed inset-x-4 bottom-20 z-50 flex flex-col items-center gap-2 nav:bottom-6"
    >
      {children}
    </div>
  );
}

/** The area of a dialog, which is empty for a moment after the dialog opens. */
function DialogArea({ children }: { children: ReactNode }) {
  const [isReady, setIsReady] = useState(false);
  useEffect(() => {
    const timer = setTimeout(() => setIsReady(true), FILLED_AFTER_MS);
    return () => clearTimeout(timer);
  }, []);
  return <Area>{isReady && children}</Area>;
}

/** Takes a message away in time. It is apart from the card, which moves when a dialog opens. */
function Clock({
  toast,
  held,
  onDone,
}: {
  toast: Toast;
  held: boolean;
  onDone: (id: number) => void;
}) {
  useEffect(() => {
    if (held || toast.tone === "bad") return undefined;
    const time = toast.action ? SHOWN_WITH_ACTION_MS : SHOWN_FOR_MS;
    const timer = setTimeout(() => onDone(toast.id), time);
    return () => clearTimeout(timer);
  }, [held, toast, onDone]);
  return null;
}

function ToastCard({
  toast,
  onHold,
  onDone,
}: {
  toast: Toast;
  onHold: (isHeld: boolean) => void;
  onDone: () => void;
}) {
  const { action } = toast;
  const act = () => {
    action?.run();
    onDone();
  };
  const hold = useRef(onHold);
  hold.current = onHold;
  // A card that goes from under the pointer never hears that the pointer left.
  useEffect(() => () => hold.current(false), []);

  return (
    // biome-ignore lint/a11y/useSemanticElements: a fieldset is for form controls
    <div
      role="group"
      aria-label={toast.text}
      onPointerEnter={() => onHold(true)}
      onPointerLeave={() => onHold(false)}
      onFocus={() => onHold(true)}
      onBlur={() => onHold(false)}
      className={`pointer-events-auto flex w-full max-w-md items-center gap-2 rounded-card border bg-card py-1.5 pr-1.5 pl-4 text-sm shadow-lg shadow-black/30 ${toast.tone === "bad" ? "border-bad/60" : "border-control/60"}`}
    >
      {toast.tone === "bad" && <Icon name="warning" className="size-4 text-bad" />}
      <p className="min-w-0 flex-1 py-1.5">{toast.text}</p>
      {action && (
        <Button
          size="small"
          look="quiet"
          className="text-accent!"
          onClick={() => (action.leavesForm ? runPastForms(act) : act())}
        >
          {action.label}
        </Button>
      )}
      <IconButton icon="close" label={m.common.dismissMessage} onClick={onDone} />
    </div>
  );
}

export function useNotify(): Notify {
  const notify = useContext(Context);
  if (!notify) throw new Error("useNotify needs a ToastProvider");
  return notify;
}
