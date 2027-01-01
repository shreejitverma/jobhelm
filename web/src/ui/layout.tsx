import { type ReactNode, useId } from "react";
import { messageOf } from "../api/client.ts";
import type { Stage } from "../api/types.ts";
import { m } from "../messages.ts";
import { Button } from "./button.tsx";
import { Icon, type IconName } from "./icons.tsx";
import { useRowFocus } from "./rows.ts";

export function PageHeader({
  title,
  intro,
  eyebrow,
  actions,
}: {
  title: string;
  intro?: ReactNode;
  eyebrow?: ReactNode;
  actions?: ReactNode;
}) {
  return (
    <header className="mb-8 flex flex-wrap items-end justify-between gap-x-8 gap-y-4">
      <div className="min-w-0">
        {eyebrow && <p className="label-mono mb-2 text-accent!">{eyebrow}</p>}
        <h1 className="text-3xl font-bold tracking-tight sm:text-4xl">{title}</h1>
        {intro && <p className="mt-2 max-w-2xl text-muted-foreground">{intro}</p>}
      </div>
      {actions && <div className="flex flex-wrap items-center gap-3">{actions}</div>}
    </header>
  );
}

export function Section({
  title,
  hint,
  count,
  actions,
  children,
  id,
  className = "",
}: {
  title: string;
  hint?: ReactNode;
  count?: string | undefined;
  actions?: ReactNode;
  children: ReactNode;
  id?: string;
  className?: string;
}) {
  const headingId = useId();
  return (
    <section id={id} aria-labelledby={headingId} className={className}>
      <div className="mb-4 flex flex-wrap items-end justify-between gap-x-4 gap-y-2">
        <div>
          <div className="flex items-baseline gap-3">
            <h2 id={headingId} className="text-lg font-bold tracking-tight">
              {title}
            </h2>
            {count && <span className="label-mono">{count}</span>}
          </div>
          {hint && <p className="mt-1 max-w-2xl text-sm text-muted-foreground">{hint}</p>}
        </div>
        {actions}
      </div>
      {children}
    </section>
  );
}

export function Card({ children, className = "" }: { children: ReactNode; className?: string }) {
  return <div className={`rounded-card border bg-card p-5 sm:p-6 ${className}`}>{children}</div>;
}

/** A bordered list whose rows are split by thin lines. */
export function RowList({ children, label }: { children: ReactNode; label?: string }) {
  const list = useRowFocus();
  return (
    <ul ref={list} aria-label={label} className="divide-y rounded-card border bg-card">
      {children}
    </ul>
  );
}

export function EmptyState({
  icon,
  title,
  body,
  children,
}: {
  icon: IconName;
  title: string;
  body: string;
  children?: ReactNode;
}) {
  return (
    <div className="flex flex-col items-center rounded-card border border-dashed border-control/60 px-6 py-12 text-center">
      <span className="mb-4 flex size-11 items-center justify-center rounded-card border bg-card text-accent">
        <Icon name={icon} className="size-5" />
      </span>
      <p className="font-bold">{title}</p>
      <p className="mt-1.5 max-w-sm text-sm leading-relaxed text-balance text-muted-foreground">
        {body}
      </p>
      {children && <div className="mt-5 flex flex-wrap justify-center gap-3">{children}</div>}
    </div>
  );
}

const noteTones = {
  info: "border-accent/30 bg-accent/5",
  warn: "border-warn/40 bg-warn/5",
  bad: "border-bad/40 bg-bad/5",
};
const noteIcons = { info: "text-accent", warn: "text-warn", bad: "text-bad" };

export function Note({
  tone = "info",
  icon,
  title,
  children,
  action,
  alert = false,
}: {
  tone?: keyof typeof noteTones;
  icon?: IconName;
  title?: string;
  children?: ReactNode;
  action?: ReactNode;
  alert?: boolean;
}) {
  return (
    <div
      role={alert ? "alert" : undefined}
      className={`flex flex-wrap items-center gap-x-4 gap-y-3 rounded-card border px-4 py-3 text-sm ${noteTones[tone]}`}
    >
      <div className="flex min-w-0 flex-1 basis-56 gap-3">
        <Icon
          name={icon ?? (tone === "info" ? "info" : "warning")}
          className={`mt-0.5 size-4 ${noteIcons[tone]}`}
        />
        <div className="min-w-0">
          {title && <p className="font-semibold">{title}</p>}
          {children && <div className="leading-relaxed text-muted-foreground">{children}</div>}
        </div>
      </div>
      {action}
    </div>
  );
}

/** A password or key that could not be removed. The server says what to do about it. */
export function LeftBehind({ warning }: { warning: string | undefined }) {
  if (!warning) return null;
  return (
    <Note tone="warn" title={m.errors.leftBehind} alert>
      {warning}
    </Note>
  );
}

export function Skeleton({ rows = 3 }: { rows?: number }) {
  return (
    <div role="status" className="space-y-3">
      <span className="sr-only">{m.common.loading}</span>
      {Array.from({ length: rows }, (_, row) => (
        <div
          // The rows never change order.
          // biome-ignore lint/suspicious/noArrayIndexKey: fixed placeholders
          key={row}
          className="h-20 animate-pulse rounded-card border bg-card motion-reduce:animate-none"
        />
      ))}
    </div>
  );
}

/**
 * Shows a resource: loading, failed, or ready. Once there is data it stays on screen,
 * with a note above it when a later refresh failed.
 */
export function Loaded<T>({
  resource,
  children,
  rows,
}: {
  resource: { data: T | undefined; error: unknown; loading: boolean; reload: () => void };
  children: (data: T) => ReactNode;
  rows?: number;
}) {
  const { data, error, loading, reload } = resource;
  const retry = (
    <Button size="small" icon="refresh" busy={loading} onClick={reload}>
      {m.common.retry}
    </Button>
  );
  if (data === undefined) {
    if (error === undefined) return <Skeleton {...(rows ? { rows } : {})} />;
    return (
      <Note tone="bad" title={m.errors.loadTitle} action={retry} alert>
        {messageOf(error)}
      </Note>
    );
  }
  return (
    <>
      {error !== undefined && (
        <div className="mb-4">
          <Note tone="warn" action={retry}>
            {m.errors.stale}
          </Note>
        </div>
      )}
      {children(data)}
    </>
  );
}

const stageDots: Record<Stage, string> = {
  saved: "border-2 border-muted-foreground",
  applied: "bg-chart-1",
  assessment: "bg-warn",
  interview: "bg-accent",
  offer: "bg-good",
  accepted: "bg-good",
  rejected: "bg-muted-foreground",
  withdrawn: "border-2 border-muted-foreground",
};

export function StageDot({ stage }: { stage: Stage }) {
  return <span aria-hidden="true" className={`size-2 shrink-0 rounded-full ${stageDots[stage]}`} />;
}

export function StageTag({ stage }: { stage: Stage }) {
  return (
    <span className="inline-flex items-center gap-2 text-sm whitespace-nowrap">
      <StageDot stage={stage} />
      {m.stages[stage]}
    </span>
  );
}

export function Tag({ children, tone }: { children: ReactNode; tone?: "warn" | "accent" }) {
  const tones = {
    plain: "text-muted-foreground",
    warn: "border-warn/40 text-warn",
    accent: "border-accent/40 text-accent",
  };
  return (
    <span
      className={`inline-flex items-center rounded border px-1.5 py-0.5 font-mono text-[0.6875rem] leading-4 whitespace-nowrap ${tones[tone ?? "plain"]}`}
    >
      {children}
    </span>
  );
}

/**
 * Facts on one line, split by dots. Empty ones are left out.
 * Each dot sits in the left padding of its fact, so the dot of a fact that starts a new line
 * falls outside the clipped edge and is not seen.
 */
export function Facts({ items, className = "" }: { items: ReactNode[]; className?: string }) {
  return (
    <div className={`overflow-hidden text-sm text-muted-foreground ${className}`}>
      <div className="-ml-4 flex flex-wrap gap-y-0.5">
        {items.filter(Boolean).map((item, index) => (
          <span
            // biome-ignore lint/suspicious/noArrayIndexKey: a fixed list with no identity
            key={index}
            className="relative min-w-0 pl-4 before:absolute before:left-1.5 before:content-['·'/'']"
          >
            {item}
          </span>
        ))}
      </div>
    </div>
  );
}

/** Text from a job board, an email, or AI. Always plain text, with its line breaks kept. */
export function PlainText({ text, className = "" }: { text: string; className?: string }) {
  return <p className={`leading-relaxed break-words whitespace-pre-wrap ${className}`}>{text}</p>;
}
