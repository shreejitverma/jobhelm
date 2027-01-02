/** Dates and numbers in the user's own locale. Undefined means the browser's language. */
const LOCALE: string | undefined = undefined;

const number = new Intl.NumberFormat(LOCALE);
const percent = new Intl.NumberFormat(LOCALE, { style: "percent", maximumFractionDigits: 0 });
const day = new Intl.DateTimeFormat(LOCALE, { day: "numeric", month: "short" });
const dayAndYear = new Intl.DateTimeFormat(LOCALE, {
  day: "numeric",
  month: "short",
  year: "numeric",
});
const fullDay = new Intl.DateTimeFormat(LOCALE, { weekday: "long", day: "numeric", month: "long" });
const moment = new Intl.DateTimeFormat(LOCALE, {
  day: "numeric",
  month: "short",
  hour: "numeric",
  minute: "2-digit",
});
const fullMoment = new Intl.DateTimeFormat(LOCALE, {
  day: "numeric",
  month: "short",
  year: "numeric",
  hour: "numeric",
  minute: "2-digit",
});
const time = new Intl.DateTimeFormat(LOCALE, { hour: "numeric", minute: "2-digit" });
const relative = new Intl.RelativeTimeFormat(LOCALE, { numeric: "auto" });
const list = new Intl.ListFormat(LOCALE, { type: "conjunction" });

const DAY_MS = 86_400_000;

/** A `YYYY-MM-DD` date is a calendar day, so it must not shift with the time zone. */
export function parseDate(value: string): Date {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(value);
  return match
    ? new Date(Number(match[1]), Number(match[2]) - 1, Number(match[3]))
    : new Date(value);
}

export function isoDate(date: Date): string {
  const month = String(date.getMonth() + 1).padStart(2, "0");
  return `${date.getFullYear()}-${month}-${String(date.getDate()).padStart(2, "0")}`;
}

export function today(): string {
  return isoDate(new Date());
}

export function addDays(date: string, days: number): string {
  const result = parseDate(date);
  result.setDate(result.getDate() + days);
  return isoDate(result);
}

/** Whole calendar days from today: negative in the past, positive in the future. */
export function daysFromToday(value: string): number {
  const date = parseDate(value);
  const now = new Date();
  const from = Date.UTC(now.getFullYear(), now.getMonth(), now.getDate());
  const to = Date.UTC(date.getFullYear(), date.getMonth(), date.getDate());
  return Math.round((to - from) / DAY_MS);
}

export function formatNumber(value: number): string {
  return number.format(value);
}

export function formatPercent(value: number): string {
  return percent.format(value);
}

export function formatDate(value: string): string {
  const date = parseDate(value);
  // In January, "19 Dec" is clear without the year. Ten months away, it is not.
  return Math.abs(daysFromToday(value)) < 300 ? day.format(date) : dayAndYear.format(date);
}

export function formatFullDay(value: string): string {
  return fullDay.format(parseDate(value));
}

export function formatMoment(value: string): string {
  return moment.format(new Date(value));
}

/** With the year, for something that can be from long ago. */
export function formatFullMoment(value: string): string {
  return fullMoment.format(new Date(value));
}

export function formatTime(value: string): string {
  return time.format(new Date(value));
}

/** "today", "yesterday", "3 days ago", and a plain date after four weeks. */
export function formatRelativeDay(value: string): string {
  const days = daysFromToday(value);
  return Math.abs(days) > 28 ? formatDate(value) : relative.format(days, "day");
}

/** "2 minutes ago" for recent moments, then days. */
export function formatAgo(value: string): string {
  const minutes = Math.round((Date.parse(value) - Date.now()) / 60_000);
  if (minutes > -60) return relative.format(Math.min(minutes, 0), "minute");
  if (minutes > -60 * 12) return relative.format(Math.round(minutes / 60), "hour");
  return formatRelativeDay(value);
}

export function formatList(values: string[]): string {
  return list.format(values);
}
