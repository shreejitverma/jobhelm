import type { AnchorHTMLAttributes, ButtonHTMLAttributes, ReactNode } from "react";
import { m } from "../messages.ts";
import { Icon, type IconName } from "./icons.tsx";

type Look = "primary" | "secondary" | "quiet" | "danger";
type Size = "normal" | "small";

const looks: Record<Look, string> = {
  primary: "bg-accent text-accent-foreground font-semibold hover:opacity-90",
  secondary:
    "border border-control/70 text-foreground font-medium hover:border-accent hover:text-accent",
  quiet: "text-muted-foreground font-medium hover:bg-muted hover:text-foreground",
  danger: "border border-bad/60 text-bad font-medium hover:bg-bad/10",
};

// Taller on phones, so every button is easy to tap.
const sizes: Record<Size, string> = {
  normal: "min-h-11 px-4 text-sm nav:min-h-10",
  small: "min-h-11 px-3 text-sm nav:min-h-8 nav:px-2.5 nav:text-[0.8125rem]",
};

function classes(look: Look, size: Size, extra: string): string {
  return `inline-flex items-center justify-center gap-2 rounded-card text-center transition-colors disabled:cursor-not-allowed disabled:opacity-50 aria-disabled:cursor-not-allowed aria-disabled:opacity-50 ${looks[look]} ${sizes[size]} ${extra}`;
}

type Shared = { look?: Look; size?: Size; icon?: IconName; children?: ReactNode };

export function Button({
  look = "secondary",
  size = "normal",
  icon,
  busy = false,
  className = "",
  children,
  onClick,
  ...rest
}: Shared & { busy?: boolean } & ButtonHTMLAttributes<HTMLButtonElement>) {
  return (
    <button
      type="button"
      className={classes(look, size, className)}
      // A disabled button loses the focus, and someone who uses the keyboard loses their place. So
      // a busy one stays, and does nothing. This stops Enter in its form, too.
      aria-disabled={busy || undefined}
      aria-busy={busy || undefined}
      {...rest}
      onClick={(event) => {
        if (busy) event.preventDefault();
        else onClick?.(event);
      }}
    >
      {busy ? <Spinner /> : icon && <Icon name={icon} />}
      {children}
    </button>
  );
}

export function LinkButton({
  look = "secondary",
  size = "normal",
  icon,
  className = "",
  children,
  ...rest
}: Shared & AnchorHTMLAttributes<HTMLAnchorElement>) {
  return (
    <a className={classes(look, size, className)} {...rest}>
      {icon && <Icon name={icon} />}
      {children}
    </a>
  );
}

/** A square button with only an icon. The label is required and shows as a tooltip. */
export function IconButton({
  icon,
  label,
  className = "",
  ...rest
}: { icon: IconName; label: string } & ButtonHTMLAttributes<HTMLButtonElement>) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      className={`inline-flex size-11 shrink-0 items-center justify-center rounded-card text-muted-foreground transition-colors hover:bg-muted hover:text-foreground nav:size-10 ${className}`}
      {...rest}
    >
      <Icon name={icon} className="size-5" />
    </button>
  );
}

const WEB_LINK = /^https?:\/\//i;

/**
 * A link that leaves JobHelm. The address can come from a job board or an email,
 * so anything that is not a web link is not rendered as one.
 */
export function ExternalLink({
  href,
  look,
  size,
  children,
  className = "",
}: {
  href: string;
  look?: Look;
  size?: Size;
  children: ReactNode;
  className?: string;
}) {
  if (!WEB_LINK.test(href)) return null;
  const props = { href, target: "_blank", rel: "noopener noreferrer" };
  const content = (
    <>
      {children}
      <span className="sr-only"> ({m.common.opensNewTab})</span>
    </>
  );
  if (look) {
    return (
      <LinkButton
        {...props}
        look={look}
        size={size ?? "normal"}
        icon="external"
        className={className}
      >
        {content}
      </LinkButton>
    );
  }
  return (
    <a {...props} className={`text-accent underline underline-offset-4 ${className}`}>
      {content}
    </a>
  );
}

export function Spinner() {
  return (
    <span
      aria-hidden="true"
      className="size-4 shrink-0 animate-spin rounded-full border-2 border-current border-t-transparent motion-reduce:animate-none"
    />
  );
}
