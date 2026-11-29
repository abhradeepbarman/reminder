import { dayLabel } from "../lib/time";
import type { Item, ItemState } from "../lib/types";
import { Icon, type IconName } from "./Icon";

export type ItemAction = "complete" | "pending" | "remind" | "archive" | "reopen" | "delete" | "edit";

export const STATE_LABEL: Record<ItemState, string> = {
  overdue: "Due",
  upcoming: "Upcoming",
  pending: "Pending",
  completed: "Completed",
  archived: "Archived",
};

/** Which quick actions make sense for each dashboard bucket. */
export function actionsFor(item: Item): { action: ItemAction; label: string; icon: IconName; primary?: boolean }[] {
  switch (item.state) {
    case "overdue":
      return [
        { action: "complete", label: "Done", icon: "check", primary: true },
        { action: "remind", label: "Remind again", icon: "clock" },
        { action: "pending", label: "Pending", icon: "pause" },
      ];
    case "upcoming":
      return [
        { action: "complete", label: "Done", icon: "check" },
        { action: "remind", label: "Reschedule", icon: "clock" },
      ];
    case "pending":
      return [
        { action: "remind", label: "Set reminder", icon: "bell", primary: true },
        { action: "complete", label: "Done", icon: "check" },
      ];
    case "completed":
      return [
        { action: "reopen", label: "Reopen", icon: "undo" },
        { action: "archive", label: "Archive", icon: "archive" },
      ];
    case "archived":
      return [
        { action: "reopen", label: "Restore", icon: "undo" },
        { action: "delete", label: "Delete", icon: "trash" },
      ];
  }
}

export function dueLabel(item: Item): string | null {
  const r = item.reminder;
  if (!r) return null;
  if (item.state === "upcoming") return `Reminds ${dayLabel(r.dueAt)}`;
  return `Due ${dayLabel(r.dueAt)}`;
}

function deliveryNote(item: Item): { text: string; tone: "ok" | "warn" } | null {
  const r = item.reminder;
  if (!r || item.state !== "overdue") return null;
  switch (r.status) {
    case "sent":
      return { text: "Email sent", tone: "ok" };
    case "failed":
      return { text: "Email failed", tone: "warn" };
    case "notified":
      return { text: "No email configured", tone: "warn" };
    case "scheduled":
      return r.attempts > 0 ? { text: "Retrying email…", tone: "warn" } : { text: "Sending…", tone: "ok" };
  }
}

function host(url: string): string {
  try {
    return new URL(url).host;
  } catch {
    return url;
  }
}

interface Props {
  item: Item;
  onOpen: (item: Item) => void;
  onAction: (item: Item, action: ItemAction) => void;
}

export function ItemCard({ item, onOpen, onAction }: Props) {
  const note = deliveryNote(item);
  const due = dueLabel(item);

  return (
    <article className={`card item-card state-${item.state}`}>
      <button className="item-main" onClick={() => onOpen(item)}>
        <div className="item-top">
          <span className={`badge priority-${item.priority}`}>{item.priority}</span>
          <span className={`badge badge-state state-${item.state}`}>{STATE_LABEL[item.state]}</span>
          {note && <span className={`delivery delivery-${note.tone}`}>{note.text}</span>}
        </div>
        <h3 className="item-title">{item.title}</h3>
        {item.description && <p className="item-desc">{item.description}</p>}
        <div className="item-meta">
          {due && (
            <span className="meta">
              <Icon name="clock" size={14} /> {due}
            </span>
          )}
          {item.url && (
            <span className="meta">
              <Icon name="link" size={14} /> {host(item.url)}
            </span>
          )}
        </div>
      </button>
      <div className="item-actions">
        {actionsFor(item).map((a) => (
          <button
            key={a.action}
            className={`btn btn-sm ${a.primary ? "btn-primary" : "btn-ghost"}`}
            onClick={() => onAction(item, a.action)}
          >
            <Icon name={a.icon} size={15} />
            {a.label}
          </button>
        ))}
      </div>
    </article>
  );
}
