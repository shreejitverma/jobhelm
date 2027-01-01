import { useEffect, useRef } from "react";
import { m } from "../messages.ts";
import { Button } from "../ui/button.tsx";
import { Note } from "../ui/layout.tsx";

/** One field that changed elsewhere: its name, its value now, and whether it was changed here too. */
export type Newer = { label: string; value: string; changedHere: boolean };

/** The fields that differ, as they are in `draft`. */
export function differences<T extends object>(draft: T, other: T): Partial<T> {
  const keys = Object.keys(draft) as (keyof T)[];
  return Object.fromEntries(
    keys.filter((key) => draft[key] !== other[key]).map((key) => [key, draft[key]]),
  ) as Partial<T>;
}

/**
 * Shows what changed in another window after something was opened here, and asks what to keep.
 * Until that is answered, the form must neither save nor remove anything: its owner has not seen
 * what would be lost.
 */
export function Conflict({
  title,
  body,
  newer,
  onKeep,
  onUseNewer,
}: {
  title: string;
  body: string;
  newer: Newer[];
  /** Null when nothing was typed here, so that there is nothing to keep. */
  onKeep: (() => void) | null;
  onUseNewer: () => void;
}) {
  const box = useRef<HTMLDivElement>(null);
  // The button that was pressed can be far below, and this can be out of sight.
  useEffect(() => box.current?.focus(), []);
  return (
    <div ref={box} tabIndex={-1} className="outline-none">
      <Note tone="warn" title={title} alert>
        <p>
          {body} {onKeep && m.conflict.stillHere}
        </p>
        <ul className="my-2 list-disc space-y-1 pl-5 text-foreground">
          {newer.map(({ label, value, changedHere }) => (
            <li key={label} className="break-words whitespace-pre-line">
              {m.conflict.now(label, value || m.conflict.empty)}
              {changedHere && <span className="block text-warn">{m.conflict.both}</span>}
            </li>
          ))}
        </ul>
        {onKeep && <p>{m.conflict.choose}</p>}
        <div className="mt-3 flex flex-wrap gap-3">
          {onKeep && (
            <Button size="small" look="primary" onClick={onKeep}>
              {m.conflict.keepMine}
            </Button>
          )}
          <Button size="small" onClick={onUseNewer}>
            {m.conflict.useNewer}
          </Button>
        </div>
      </Note>
    </div>
  );
}
