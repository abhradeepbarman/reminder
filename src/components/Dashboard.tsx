import { useCallback, useEffect, useMemo, useState } from "react";
import { api, errorMessage, onRemindersChanged } from "../lib/api";
import type { Item, ItemState, Priority } from "../lib/types";
import { useConfirm } from "./Confirm";
import { Icon, type IconName } from "./Icon";
import { ItemCard, type ItemAction } from "./ItemCard";
import { ItemDetail } from "./ItemDetail";
import { ItemForm } from "./ItemForm";
import { RescheduleDialog } from "./RescheduleDialog";
import { SmtpSettings } from "./SmtpSettings";
import { useToast } from "./Toasts";

type Tab = ItemState | "all";
type Dialog =
  | { kind: "create" }
  | { kind: "edit"; item: Item }
  | { kind: "detail"; id: number }
  | { kind: "remind"; item: Item }
  | { kind: "smtp" }
  | null;

const STATS: { state: ItemState; label: string; icon: IconName }[] = [
  { state: "overdue", label: "Due now", icon: "alert" },
  { state: "upcoming", label: "Upcoming", icon: "clock" },
  { state: "pending", label: "Pending", icon: "pause" },
  { state: "completed", label: "Completed", icon: "check" },
];

const EMPTY: Record<Tab, string> = {
  overdue: "Nothing needs your attention right now.",
  upcoming: "No upcoming reminders.",
  pending: "No pending items. Items you mark pending without a new reminder show up here.",
  completed: "Nothing completed yet.",
  archived: "No archived items.",
  all: "No items yet. Create one to get started.",
};

const PRIORITY_RANK: Record<Priority, number> = { urgent: 0, high: 1, medium: 2, low: 3 };

function sortItems(items: Item[], tab: Tab): Item[] {
  const byDue = (a: Item, b: Item) => (a.reminder?.dueAt ?? Infinity) - (b.reminder?.dueAt ?? Infinity);
  const byPriority = (a: Item, b: Item) => PRIORITY_RANK[a.priority] - PRIORITY_RANK[b.priority];
  const copy = [...items];
  switch (tab) {
    case "overdue":
      return copy.sort((a, b) => byPriority(a, b) || byDue(a, b));
    case "upcoming":
      return copy.sort(byDue);
    case "completed":
      return copy.sort((a, b) => (b.completedAt ?? 0) - (a.completedAt ?? 0));
    default:
      return copy.sort((a, b) => byPriority(a, b) || b.updatedAt - a.updatedAt);
  }
}

export function Dashboard() {
  const toast = useToast();
  const confirm = useConfirm();
  const [items, setItems] = useState<Item[]>([]);
  const [loaded, setLoaded] = useState(false);
  const [tab, setTab] = useState<Tab | null>(null);
  const [query, setQuery] = useState("");
  const [dialog, setDialog] = useState<Dialog>(null);
  const [smtpConfigured, setSmtpConfigured] = useState(true);

  const refresh = useCallback(async () => {
    try {
      setItems(await api.listItems());
    } catch (e) {
      toast(errorMessage(e), "error");
    } finally {
      setLoaded(true);
    }
  }, [toast]);

  const checkSmtp = useCallback(() => {
    api
      .smtpGet()
      .then((v) => setSmtpConfigured(!!v?.enabled))
      .catch(() => {});
  }, []);

  useEffect(() => {
    refresh();
    checkSmtp();
    const unlisten = onRemindersChanged(refresh);
    // Re-fetch periodically so items move from "upcoming" to "due" on time.
    const timer = setInterval(refresh, 30_000);
    const onFocus = () => refresh();
    window.addEventListener("focus", onFocus);
    return () => {
      unlisten.then((f) => f());
      clearInterval(timer);
      window.removeEventListener("focus", onFocus);
    };
  }, [refresh, checkSmtp]);

  const counts = useMemo(() => {
    const c: Record<Tab, number> = { overdue: 0, upcoming: 0, pending: 0, completed: 0, archived: 0, all: 0 };
    for (const i of items) {
      c[i.state]++;
      if (i.state !== "archived") c.all++;
    }
    return c;
  }, [items]);

  const activeTab: Tab = tab ?? (counts.overdue > 0 ? "overdue" : "upcoming");

  const visible = useMemo(() => {
    const q = query.trim().toLowerCase();
    const filtered = items.filter((i) => {
      const inTab = activeTab === "all" ? i.state !== "archived" : i.state === activeTab;
      if (!inTab) return false;
      if (!q) return true;
      return [i.title, i.description, i.notes, i.url].some((f) => f.toLowerCase().includes(q));
    });
    return sortItems(filtered, activeTab);
  }, [items, activeTab, query]);

  async function run(promise: Promise<unknown>, success: string) {
    try {
      await promise;
      toast(success, "success");
    } catch (e) {
      toast(errorMessage(e), "error");
    }
    await refresh();
  }

  async function handleAction(item: Item, action: ItemAction) {
    switch (action) {
      case "complete":
        return run(api.setStatus(item.id, "completed"), "Marked as done");
      case "pending":
        return run(api.markPending(item.id), "Marked as pending");
      case "archive":
        return run(api.setStatus(item.id, "archived"), "Archived");
      case "reopen":
        return run(api.setStatus(item.id, "active"), "Reopened");
      case "remind":
        return setDialog({ kind: "remind", item });
      case "edit":
        return setDialog({ kind: "edit", item });
      case "delete":
        if (await confirm("Delete item", `Delete “${item.title}” and its reminder history? This cannot be undone.`)) {
          if (dialog?.kind === "detail") setDialog(null);
          return run(api.deleteItem(item.id), "Deleted");
        }
    }
  }

  const detailItem = dialog?.kind === "detail" ? items.find((i) => i.id === dialog.id) : undefined;

  return (
    <div className="app">
      <header className="topbar">
        <div className="brand">
          <span className="logo-mark small">
            <Icon name="bell" size={16} />
          </span>
          <span>Reminder</span>
        </div>

        <label className="search">
          <Icon name="search" size={16} />
          <input value={query} onChange={(e) => setQuery(e.target.value)} placeholder="Search items" />
        </label>

        <div className="topbar-actions">
          <button className="btn btn-primary hide-mobile" onClick={() => setDialog({ kind: "create" })}>
            <Icon name="plus" size={16} /> New item
          </button>
          <button
            className="icon-btn has-dot"
            data-dot={!smtpConfigured || undefined}
            onClick={() => setDialog({ kind: "smtp" })}
            title="Email settings"
            aria-label="Email settings"
          >
            <Icon name="mail" />
          </button>
        </div>
      </header>

      <main className="content">
        {!smtpConfigured && (
          <div className="banner">
            <Icon name="mail" />
            <span>Email reminders are off. You'll only get desktop notifications.</span>
            <button className="btn btn-sm btn-secondary" onClick={() => setDialog({ kind: "smtp" })}>
              Set up email
            </button>
          </div>
        )}

        <section className="stats">
          {STATS.map((s) => (
            <button
              key={s.state}
              className={`stat stat-${s.state} ${activeTab === s.state ? "stat-active" : ""}`}
              onClick={() => setTab(s.state)}
            >
              <span className="stat-icon">
                <Icon name={s.icon} size={18} />
              </span>
              <span className="stat-count">{counts[s.state]}</span>
              <span className="stat-label">{s.label}</span>
            </button>
          ))}
        </section>

        <nav className="tabs" aria-label="Filter">
          {(["overdue", "upcoming", "pending", "completed", "archived", "all"] as Tab[]).map((t) => (
            <button
              key={t}
              className={`tab ${activeTab === t ? "tab-active" : ""}`}
              onClick={() => setTab(t)}
            >
              {t === "overdue" ? "Due" : t[0].toUpperCase() + t.slice(1)}
              <span className="tab-count">{counts[t]}</span>
            </button>
          ))}
        </nav>

        {loaded && visible.length === 0 ? (
          <div className="empty">
            <p>{query ? "No items match your search." : EMPTY[activeTab]}</p>
            {!query && (activeTab === "all" || activeTab === "upcoming") && (
              <button className="btn btn-primary" onClick={() => setDialog({ kind: "create" })}>
                <Icon name="plus" size={16} /> New item
              </button>
            )}
          </div>
        ) : (
          <div className="item-list">
            {visible.map((item) => (
              <ItemCard
                key={item.id}
                item={item}
                onOpen={(i) => setDialog({ kind: "detail", id: i.id })}
                onAction={handleAction}
              />
            ))}
          </div>
        )}
      </main>

      <button className="fab" onClick={() => setDialog({ kind: "create" })} aria-label="New item">
        <Icon name="plus" size={24} />
      </button>

      {dialog?.kind === "create" && (
        <ItemForm
          onClose={() => setDialog(null)}
          onSaved={(item) => {
            setDialog(null);
            toast(item.state === "overdue" ? "Item created, sending reminder now" : "Item created", "success");
            setTab(item.state);
            refresh();
          }}
        />
      )}
      {dialog?.kind === "edit" && (
        <ItemForm
          item={dialog.item}
          onClose={() => setDialog({ kind: "detail", id: dialog.item.id })}
          onSaved={(item) => {
            setDialog({ kind: "detail", id: item.id });
            toast("Saved", "success");
            refresh();
          }}
        />
      )}
      {dialog?.kind === "remind" && (
        <RescheduleDialog
          item={dialog.item}
          onClose={() => setDialog(null)}
          onSaved={(item) => {
            setDialog(null);
            toast(item.state === "overdue" ? "Sending reminder now" : "Reminder scheduled", "success");
            refresh();
          }}
        />
      )}
      {detailItem && <ItemDetail item={detailItem} onClose={() => setDialog(null)} onAction={handleAction} />}
      {dialog?.kind === "smtp" && (
        <SmtpSettings
          onClose={() => {
            setDialog(null);
            checkSmtp();
          }}
        />
      )}
    </div>
  );
}
