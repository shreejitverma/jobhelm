import { type KeyboardEvent, type ReactNode, useEffect, useId, useRef, useState } from "react";
import { Icon } from "./icons.tsx";

export type MenuOption<T extends string> = { value: T; label: string; note?: string };

const EDGE = 8;

/**
 * A button that opens a short list of choices.
 * Arrow keys, Home, End, and the first letter move between them; Escape closes.
 */
export function ChoiceMenu<T extends string>({
  label,
  title,
  options,
  current,
  onChoose,
  children,
  className = "",
  buttonProps = {},
}: {
  /** The full name of the button for screen readers. */
  label: string;
  title: string;
  options: readonly MenuOption<T>[];
  current: T;
  onChoose: (value: T) => void;
  children: ReactNode;
  className?: string;
  buttonProps?: Record<`data-${string}`, string>;
}) {
  const [open, setOpen] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const menuId = useId();

  const items = () =>
    Array.from(list.current?.querySelectorAll<HTMLElement>('[role="menuitemradio"]') ?? []);

  const close = (returnFocus: boolean) => {
    setOpen(false);
    if (returnFocus) button.current?.focus();
  };

  useEffect(() => {
    if (!open || !button.current || !list.current) return;
    // Fixed to the window, so a scrolling column cannot cut it off.
    const at = button.current.getBoundingClientRect();
    const size = list.current.getBoundingClientRect();
    const below = at.bottom + 4 + size.height <= window.innerHeight - EDGE;
    const left = Math.min(at.left, window.innerWidth - size.width - EDGE);
    list.current.style.top = `${Math.max(EDGE, below ? at.bottom + 4 : at.top - 4 - size.height)}px`;
    list.current.style.left = `${Math.max(EDGE, left)}px`;
    const all = Array.from(list.current.querySelectorAll<HTMLElement>('[role="menuitemradio"]'));
    const checked = all.find((item) => item.getAttribute("aria-checked") === "true");
    (checked ?? all[0])?.focus({ preventScroll: true });

    const dismiss = (event: Event) => {
      const target = event.target as Node;
      if (!list.current?.contains(target) && !button.current?.contains(target)) setOpen(false);
    };
    const moved = () => setOpen(false);
    document.addEventListener("pointerdown", dismiss);
    window.addEventListener("resize", moved);
    window.addEventListener("scroll", moved, true);
    return () => {
      document.removeEventListener("pointerdown", dismiss);
      window.removeEventListener("resize", moved);
      window.removeEventListener("scroll", moved, true);
    };
  }, [open]);

  const onKeyDown = (event: KeyboardEvent) => {
    const all = items();
    const index = all.indexOf(document.activeElement as HTMLElement);
    const focus = (next: number) => all[(next + all.length) % all.length]?.focus();
    switch (event.key) {
      case "ArrowDown":
        focus(index + 1);
        break;
      case "ArrowUp":
        focus(index - 1);
        break;
      case "Home":
        focus(0);
        break;
      case "End":
        focus(-1);
        break;
      case "Escape":
        close(true);
        break;
      case "Tab":
        close(true);
        return;
      default: {
        if (event.key.length !== 1 || event.key === " ") return;
        const letter = event.key.toLocaleLowerCase();
        const ordered = [...all.slice(index + 1), ...all.slice(0, index + 1)];
        ordered
          .find((item) => item.textContent?.trim().toLocaleLowerCase().startsWith(letter))
          ?.focus();
      }
    }
    event.preventDefault();
    event.stopPropagation();
  };

  return (
    <>
      <button
        {...buttonProps}
        ref={button}
        type="button"
        aria-label={label}
        aria-haspopup="menu"
        aria-expanded={open}
        aria-controls={open ? menuId : undefined}
        className={className}
        onClick={() => setOpen(!open)}
        onKeyDown={(event) => {
          if (event.key === "ArrowDown" && !open) {
            event.preventDefault();
            setOpen(true);
          }
        }}
      >
        {children}
      </button>
      {open && (
        <div
          ref={list}
          id={menuId}
          role="menu"
          tabIndex={-1}
          aria-label={title}
          onKeyDown={onKeyDown}
          className="fixed z-40 min-w-48 rounded-card border border-control/60 bg-card p-1 shadow-xl shadow-black/40"
        >
          <p role="presentation" className="label-mono px-3 pt-2 pb-1.5">
            {title}
          </p>
          {options.map((option) => (
            <button
              key={option.value}
              type="button"
              role="menuitemradio"
              aria-checked={option.value === current}
              tabIndex={-1}
              onClick={() => {
                close(true);
                if (option.value !== current) onChoose(option.value);
              }}
              className="flex min-h-10 w-full items-center gap-2 rounded px-3 text-left text-sm hover:bg-muted focus:bg-muted nav:min-h-8"
            >
              <Icon
                name="check"
                className={`size-4 text-accent ${option.value === current ? "" : "invisible"}`}
              />
              {option.label}
            </button>
          ))}
        </div>
      )}
    </>
  );
}
