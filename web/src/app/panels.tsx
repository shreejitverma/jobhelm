import { createContext, type ReactNode, useContext, useMemo, useState } from "react";
import type { Application, ApplicationDraft } from "../api/types.ts";
import { AddApplication, ApplicationPanel } from "./application.tsx";

type Panels = {
  openApplication: (id: number) => void;
  addApplication: (
    start?: Partial<ApplicationDraft>,
    onAdded?: (added: Application) => void,
  ) => void;
};
type Open =
  | { kind: "view"; id: number; turn: number }
  | {
      kind: "add";
      start: Partial<ApplicationDraft>;
      onAdded: ((added: Application) => void) | undefined;
    };

const Context = createContext<Panels | null>(null);
let turns = 0;

/** Lets any page open an application, or the form to add one, without leaving the page. */
export function PanelProvider({ children }: { children: ReactNode }) {
  const [open, setOpen] = useState<Open | null>(null);
  const close = () => setOpen(null);
  const panels = useMemo<Panels>(
    () => ({
      openApplication: (id) => {
        turns += 1;
        setOpen({ kind: "view", id, turn: turns });
      },
      addApplication: (start = {}, onAdded) => setOpen({ kind: "add", start, onAdded }),
    }),
    [],
  );
  return (
    <Context value={panels}>
      {children}
      {open?.kind === "view" && <ApplicationPanel key={open.turn} id={open.id} onClose={close} />}
      {open?.kind === "add" && (
        <AddApplication start={open.start} onAdded={open.onAdded} onClose={close} />
      )}
    </Context>
  );
}

export function usePanels(): Panels {
  const panels = useContext(Context);
  if (!panels) throw new Error("usePanels needs a PanelProvider");
  return panels;
}
