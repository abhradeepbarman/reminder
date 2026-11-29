import { useEffect, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, errorMessage } from "../lib/api";
import { formatDate, formatDateTime } from "../lib/time";
import type { HistoryEntry, Item } from "../lib/types";
import { Icon } from "./Icon";
import { STATE_LABEL, actionsFor, dueLabel, type ItemAction } from "./ItemCard";
import { Modal } from "./Modal";
import { useToast } from "./Toasts";

const EVENT_LABEL: Record<string, string> = {
  created: "Created",
  edited: "Edited",
  scheduled: "Reminder scheduled",
  rescheduled: "Reminder rescheduled",
  email_sent: "Reminder email sent",
  email_retry: "Email attempt failed, will retry",
  email_failed: "Email delivery failed",
  notified: "Reminder fired (no email configured)",
  marked_pending: "Marked pending",
  completed: "Marked completed",
  archived: "Archived",
  reopened: "Reopened",
};

function describe(h: HistoryEntry): string {
  if ((h.event === "scheduled" || h.event === "rescheduled") && /^\d+$/.test(h.detail)) {
    return `for ${formatDate(Number(h.detail))}`;
  }
  return h.detail;
}

interface Props {
  item: Item;
  onClose: () => void;
  onAction: (item: Item, action: ItemAction) => void;
}

export function ItemDetail({ item, onClose, onAction }: Props) {
  const toast = useToast();
  const [history, setHistory] = useState<HistoryEntry[]>([]);

  useEffect(() => {
    api.history(item.id).then(setHistory).catch((e) => toast(errorMessage(e), "error"));
  }, [item.id, item.updatedAt, item.reminder?.status, toast]);

  const r = item.reminder;
  const quick = actionsFor(item);
  const candidates: { action: ItemAction; label: string }[] = [
    { action: "edit", label: "Edit" },
    ...(item.status !== "archived" ? [{ action: "archive" as const, label: "Archive" }] : []),
    { action: "delete", label: "Delete" },
  ];
  const extra = candidates.filter((a) => !quick.some((q) => q.action === a.action));

  return (
    <Modal title="Item" onClose={onClose} wide>
      <div className="detail">
        <div className="item-top">
          <span className={`badge priority-${item.priority}`}>{item.priority}</span>
          <span className={`badge badge-state state-${item.state}`}>{STATE_LABEL[item.state]}</span>
        </div>
        <h2 className="detail-title">{item.title}</h2>

        {r && (
          <div className={`reminder-box state-${item.state}`}>
            <Icon name="bell" />
            <div>
              <strong>{dueLabel(item)}</strong>
              <div className="muted">{formatDate(r.dueAt)}</div>
              {r.lastError && r.status !== "sent" && <div className="error-text">{r.lastError}</div>}
            </div>
          </div>
        )}

        <div className="detail-actions">
          {quick.map((a) => (
            <button
              key={a.action}
              className={`btn ${a.primary ? "btn-primary" : "btn-secondary"}`}
              onClick={() => onAction(item, a.action)}
            >
              <Icon name={a.icon} size={16} /> {a.label}
            </button>
          ))}
          {extra.map((a) => (
            <button
              key={a.action}
              className={`btn btn-ghost ${a.action === "delete" ? "btn-danger" : ""}`}
              onClick={() => onAction(item, a.action)}
            >
              {a.label}
            </button>
          ))}
        </div>

        {item.description && (
          <section>
            <h4>Description</h4>
            <p className="prewrap">{item.description}</p>
          </section>
        )}
        {item.url && (
          <section>
            <h4>Reference</h4>
            <button className="link" onClick={() => openUrl(item.url)}>
              <Icon name="link" size={14} /> {item.url}
            </button>
          </section>
        )}
        {item.notes && (
          <section>
            <h4>Notes</h4>
            <p className="prewrap">{item.notes}</p>
          </section>
        )}

        <section>
          <h4>History</h4>
          <ol className="timeline">
            {history.map((h) => (
              <li key={h.id}>
                <span className="timeline-dot" />
                <div>
                  <div>
                    {EVENT_LABEL[h.event] ?? h.event} <span className="muted">{describe(h)}</span>
                  </div>
                  <div className="muted small">{formatDateTime(h.createdAt)}</div>
                </div>
              </li>
            ))}
          </ol>
        </section>
      </div>
    </Modal>
  );
}
