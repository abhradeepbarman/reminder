import { addDaysIso, formatDate, parseIsoDate, PRESETS } from "../lib/time";
import type { ReminderRequest } from "../lib/types";

export type ReminderChoice =
  | { kind: "none" }
  | { kind: "now" }
  | { kind: "days"; days: number }
  | { kind: "date"; date: string };

/** Converts the picker state to the backend request; null if a custom date is missing/invalid. */
export function toRequest(choice: ReminderChoice): ReminderRequest | null {
  switch (choice.kind) {
    case "none":
      return { kind: "none" };
    case "now":
      return { kind: "now" };
    case "days":
      return { kind: "date", date: addDaysIso(choice.days) };
    case "date":
      return parseIsoDate(choice.date) && choice.date >= addDaysIso(0) ? { kind: "date", date: choice.date } : null;
  }
}

interface Props {
  value: ReminderChoice;
  onChange: (c: ReminderChoice) => void;
  allowNone?: boolean;
}

export function ReminderPicker({ value, onChange, allowNone }: Props) {
  const req = toRequest(value);
  const chip = (active: boolean, label: string, next: ReminderChoice, extra = "") => (
    <button
      key={label}
      type="button"
      role="radio"
      aria-checked={active}
      className={`chip ${extra} ${active ? "chip-active" : ""}`}
      onClick={() => onChange(next)}
    >
      {label}
    </button>
  );

  let hint: string | null = null;
  if (req?.kind === "now") hint = "The reminder email is sent right away.";
  if (req?.kind === "date") hint = `Reminds you on ${formatDate(parseIsoDate(req.date)!)}`;
  if (value.kind === "date" && !req) hint = "Pick today or a later date.";

  return (
    <div className="reminder-picker">
      <div className="chips" role="radiogroup" aria-label="Remind me">
        {allowNone && chip(value.kind === "none", "No reminder", { kind: "none" })}
        {chip(value.kind === "now", "Send now", { kind: "now" }, "chip-now")}
        {PRESETS.map((p) =>
          chip(value.kind === "days" && value.days === p.days, p.label, { kind: "days", days: p.days }),
        )}
        {chip(value.kind === "date", "Pick a date…", {
          kind: "date",
          date: value.kind === "date" ? value.date : addDaysIso(1),
        })}
      </div>
      {value.kind === "date" && (
        <input
          type="date"
          className="input"
          aria-label="Reminder date"
          value={value.date}
          min={addDaysIso(0)}
          onChange={(e) => onChange({ kind: "date", date: e.target.value })}
        />
      )}
      {hint && <p className={`hint ${value.kind === "date" && !req ? "error-text" : ""}`}>{hint}</p>}
    </div>
  );
}
