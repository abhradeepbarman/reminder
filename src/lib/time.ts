export const nowSec = () => Math.floor(Date.now() / 1000);

export interface Preset {
  id: string;
  label: string;
  days: number;
}

/** Reminders are day-based: they arrive at the start of the chosen day. */
export const PRESETS: Preset[] = [
  { id: "1d", label: "Tomorrow", days: 1 },
  { id: "3d", label: "In 3 days", days: 3 },
  { id: "7d", label: "In 7 days", days: 7 },
];

const pad = (n: number) => String(n).padStart(2, "0");

/** Local calendar date as YYYY-MM-DD. */
export function isoDate(d: Date): string {
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

/** Today's local date plus `days`, as YYYY-MM-DD. */
export function addDaysIso(days: number, from = new Date()): string {
  const d = new Date(from.getFullYear(), from.getMonth(), from.getDate() + days);
  return isoDate(d);
}

/** Parses YYYY-MM-DD as a local date (not UTC, unlike `new Date("YYYY-MM-DD")`). */
export function parseIsoDate(value: string): Date | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(value);
  if (!m) return null;
  const d = new Date(Number(m[1]), Number(m[2]) - 1, Number(m[3]));
  return d.getMonth() === Number(m[2]) - 1 ? d : null;
}

const dateFmt = new Intl.DateTimeFormat(undefined, { weekday: "short", day: "numeric", month: "short", year: "numeric" });
const dateTimeFmt = new Intl.DateTimeFormat(undefined, {
  day: "numeric",
  month: "short",
  hour: "2-digit",
  minute: "2-digit",
});

export function formatDate(tsOrDate: number | Date): string {
  return dateFmt.format(typeof tsOrDate === "number" ? new Date(tsOrDate * 1000) : tsOrDate);
}

/** Used for history entries, where the exact time is useful. */
export function formatDateTime(ts: number): string {
  return dateTimeFmt.format(new Date(ts * 1000));
}

function startOfDay(d: Date): number {
  return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
}

/** Calendar-day distance from `now` to `ts` (DST-safe). */
export function daysFromToday(ts: number, now = nowSec()): number {
  return Math.round((startOfDay(new Date(ts * 1000)) - startOfDay(new Date(now * 1000))) / 86_400_000);
}

/** "today", "tomorrow", "yesterday", "in 5 days", "3 days ago". */
export function dayLabel(ts: number, now = nowSec()): string {
  const d = daysFromToday(ts, now);
  if (d === 0) return "today";
  if (d === 1) return "tomorrow";
  if (d === -1) return "yesterday";
  return d > 0 ? `in ${d} days` : `${-d} days ago`;
}
