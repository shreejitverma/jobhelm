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
import { useTopDialog } from "./dialog.tsx";
import { Icon } from "./icons.tsx";

type Action = { label: string; run: () => void };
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

  const dialog = useTopDialog();
  const area = (
    // Always in the page, so screen readers hear each message as it arrives.
    <div
      role="status"
      aria-live="polite"
      className="pointer-events-none fixed inset-x-4 bottom-20 z-50 flex flex-col items-center gap-2 nav:bottom-6"
    >
      {toasts.map((toast) => (
        <ToastCard key={toast.id} toast={toast} onDone={() => remove(toast.id)} />
      ))}
    </div>
  );
  return (
    <Context value={notify}>
      {children}
      {dialog ? createPortal(area, dialog) : area}
    </Context>
  );
}

function ToastCard({ toast, onDone }: { toast: Toast; onDone: () => void }) {
  const [held, setHeld] = useState(false);
  const done = useRef(onDone);
  done.current = onDone;

  useEffect(() => {
    // The clock stops while the pointer or the keyboard is on the message.
    if (held || toast.tone === "bad") return;
    const time = toast.action ? SHOWN_WITH_ACTION_MS : SHOWN_FOR_MS;
    const timer = setTimeout(() => done.current(), time);
    return () => clearTimeout(timer);
  }, [held, toast]);

  return (
    // biome-ignore lint/a11y/useSemanticElements: a fieldset is for form controls
    <div
      role="group"
      aria-label={toast.text}
      onPointerEnter={() => setHeld(true)}
      onPointerLeave={() => setHeld(false)}
      onFocus={() => setHeld(true)}
      onBlur={() => setHeld(false)}
      className={`pointer-events-auto flex w-full max-w-md items-center gap-2 rounded-card border bg-card py-1.5 pr-1.5 pl-4 text-sm shadow-lg shadow-black/30 ${toast.tone === "bad" ? "border-bad/60" : "border-control/60"}`}
    >
      {toast.tone === "bad" && <Icon name="warning" className="size-4 text-bad" />}
      <p className="min-w-0 flex-1 py-1.5">{toast.text}</p>
      {toast.action && (
        <Button
          size="small"
          look="quiet"
          className="text-accent!"
          onClick={() => {
            toast.action?.run();
            onDone();
          }}
        >
          {toast.action.label}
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
