import {
  type InputHTMLAttributes,
  type ReactNode,
  type SelectHTMLAttributes,
  type TextareaHTMLAttributes,
  useId,
} from "react";
import { m } from "../messages.ts";

type Labelled = {
  label: string;
  /** Only for screen readers, when the place on the page says it to everyone else. */
  hideLabel?: boolean;
  hint?: ReactNode;
  error?: string | undefined;
  optional?: boolean;
  className?: string;
};

/** Empties a field after it was sent, unless something else was typed in the meantime. */
export const clearIfSent = (sent: string) => (now: string) => (now === sent ? "" : now);

type Ids = { id: string; describedBy: string | undefined };

/** A label, its control, a hint, and an error, tied together for screen readers. */
function Field({
  label,
  hideLabel = false,
  hint,
  error,
  optional,
  className = "",
  children,
}: Labelled & { children: (ids: Ids) => ReactNode }) {
  const id = useId();
  const describedBy =
    [hint ? `${id}-hint` : "", error ? `${id}-error` : ""].filter(Boolean).join(" ") || undefined;
  return (
    <div className={className}>
      <label htmlFor={id} className={hideLabel ? "sr-only" : "mb-1.5 block text-sm font-medium"}>
        {label}
        {optional && (
          <span className="font-normal text-muted-foreground"> ({m.common.optional})</span>
        )}
      </label>
      {children({ id, describedBy })}
      {hint && (
        <p id={`${id}-hint`} className="mt-1.5 text-[0.8125rem] leading-snug text-muted-foreground">
          {hint}
        </p>
      )}
      {error && (
        <p id={`${id}-error`} role="alert" className="mt-1.5 text-[0.8125rem] font-medium text-bad">
          {error}
        </p>
      )}
    </div>
  );
}

export function TextField({
  label,
  hint,
  error,
  optional,
  className,
  ...rest
}: Labelled & Omit<InputHTMLAttributes<HTMLInputElement>, "id">) {
  return (
    <Field {...{ label, hint, error, optional, className }}>
      {({ id, describedBy }) => (
        <input
          {...rest}
          id={id}
          className="field"
          aria-invalid={error ? true : undefined}
          aria-describedby={describedBy}
        />
      )}
    </Field>
  );
}

/** Nobody applies for a job before this. A year typed as "27" is the year 27. */
const EARLIEST = "2000-01-01";
/** Without this, the year takes six figures. */
const LATEST = "2100-12-31";

/**
 * Why a date cannot be used. A browser says "empty" for a date that is only half filled in, or that
 * does not exist, and only the field itself knows that something was typed.
 */
export function dateProblem(field: HTMLInputElement): string | undefined {
  if (field.validity.badInput) return m.dates.unclear;
  return field.value && field.value < EARLIEST ? m.dates.year : undefined;
}

/** A date, or null. What is half filled in is reported, so that it is never dropped in silence. */
export function DateField({
  onChange,
  onUnclear,
  ...rest
}: Omit<Parameters<typeof TextField>[0], "onChange" | "type"> & {
  onChange: (date: string | null) => void;
  onUnclear?: (isUnclear: boolean) => void;
}) {
  // Filling in a part sends no change, so this looks after every key, and when the field is left.
  const look = (event: { currentTarget: HTMLInputElement }) =>
    onUnclear?.(event.currentTarget.validity.badInput);
  return (
    <TextField
      min={EARLIEST}
      max={LATEST}
      {...rest}
      type="date"
      onKeyUp={look}
      onBlur={look}
      onChange={(event) => {
        onChange(event.target.value || null);
        look(event);
      }}
    />
  );
}

export function TextArea({
  label,
  hint,
  error,
  optional,
  className,
  ...rest
}: Labelled & Omit<TextareaHTMLAttributes<HTMLTextAreaElement>, "id">) {
  return (
    <Field {...{ label, hint, error, optional, className }}>
      {({ id, describedBy }) => (
        <textarea
          rows={4}
          {...rest}
          id={id}
          className="field leading-relaxed"
          aria-invalid={error ? true : undefined}
          aria-describedby={describedBy}
        />
      )}
    </Field>
  );
}

export function SelectField({
  label,
  hideLabel = false,
  hint,
  error,
  optional,
  className,
  children,
  ...rest
}: Labelled & Omit<SelectHTMLAttributes<HTMLSelectElement>, "id">) {
  return (
    <Field {...{ label, hideLabel, hint, error, optional, className }}>
      {({ id, describedBy }) => (
        <select
          {...rest}
          id={id}
          className="field"
          aria-invalid={error ? true : undefined}
          aria-describedby={describedBy}
        >
          {children}
        </select>
      )}
    </Field>
  );
}

/** Choices that can be on or off together, shown as small buttons. */
export function ChipGroup<T extends string>({
  label,
  options,
  selected,
  onChange,
}: {
  label: string;
  options: readonly { value: T; label: string }[];
  selected: readonly T[];
  onChange: (selected: T[]) => void;
}) {
  return (
    <fieldset>
      <legend className="mb-1.5 text-sm font-medium">{label}</legend>
      <div className="flex flex-wrap gap-2">
        {options.map((option) => (
          <Chip
            key={option.value}
            type="checkbox"
            checked={selected.includes(option.value)}
            onChange={(checked) =>
              onChange(
                checked
                  ? [...selected, option.value]
                  : selected.filter((value) => value !== option.value),
              )
            }
          >
            {option.label}
          </Chip>
        ))}
      </div>
    </fieldset>
  );
}

/** One choice out of a few. */
export function RadioChips<T extends string>({
  label,
  options,
  value,
  onChange,
  hideLabel = false,
}: {
  label: string;
  options: readonly { value: T; label: string }[];
  value: T;
  onChange: (value: T) => void;
  hideLabel?: boolean;
}) {
  const name = useId();
  return (
    <fieldset>
      <legend className={hideLabel ? "sr-only" : "mb-1.5 text-sm font-medium"}>{label}</legend>
      <div className="flex flex-wrap gap-2">
        {options.map((option) => (
          <Chip
            key={option.value}
            type="radio"
            name={name}
            checked={option.value === value}
            onChange={() => onChange(option.value)}
          >
            {option.label}
          </Chip>
        ))}
      </div>
    </fieldset>
  );
}

/** A real checkbox or radio button, drawn as a chip. */
function Chip({
  type,
  name,
  checked,
  onChange,
  children,
}: {
  type: "checkbox" | "radio";
  name?: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
  children: ReactNode;
}) {
  return (
    <label className="relative inline-flex min-h-11 items-center rounded-card border border-control/70 px-3 text-sm text-muted-foreground transition-colors select-none hover:border-accent hover:text-foreground has-checked:border-accent has-checked:bg-accent/10 has-checked:font-medium has-checked:text-accent has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-focus-visible:outline-accent nav:min-h-9">
      <input
        type={type}
        name={name}
        checked={checked}
        onChange={(event) => onChange(event.target.checked)}
        className="absolute inset-0 appearance-none outline-none"
      />
      {children}
    </label>
  );
}

export function Checkbox({
  label,
  checked,
  onChange,
}: {
  label: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
}) {
  return (
    <label className="inline-flex min-h-11 items-center gap-2.5 text-sm nav:min-h-9">
      <input
        type="checkbox"
        checked={checked}
        onChange={(event) => onChange(event.target.checked)}
        className="size-4 accent-accent"
      />
      {label}
    </label>
  );
}
