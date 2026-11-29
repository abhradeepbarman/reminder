import { mockIPC } from "@tauri-apps/api/mocks";
import { parseIsoDate } from "../lib/time";
import type { HistoryEntry, Item, ItemInput, ItemStatus, Reminder, ReminderRequest, SmtpInput, SmtpView } from "../lib/types";

/**
 * In-memory stand-in for the Rust commands (src-tauri/src/commands.rs) with the
 * same lifecycle rules, so UI tests exercise realistic flows. Every call is
 * recorded in `calls`.
 */
export class FakeBackend {
  items: Item[] = [];
  history = new Map<number, HistoryEntry[]>();
  smtp: SmtpView | null = null;
  calls: { cmd: string; args: Record<string, unknown> }[] = [];
  /** Make the next call to `cmd` reject with this message. */
  failNext = new Map<string, string>();
  private nextId = 1;

  now = () => Math.floor(Date.now() / 1000);

  install() {
    mockIPC((cmd, args) => this.handle(cmd, (args ?? {}) as Record<string, unknown>), { shouldMockEvents: true });
    // Tauri's mocks don't provide this; the real runtime does (used by unlisten()).
    const w = window as unknown as { __TAURI_EVENT_PLUGIN_INTERNALS__?: Record<string, unknown> };
    w.__TAURI_EVENT_PLUGIN_INTERNALS__ ??= {};
    w.__TAURI_EVENT_PLUGIN_INTERNALS__.unregisterListener ??= () => {};
    return this;
  }

  callsTo(cmd: string) {
    return this.calls.filter((c) => c.cmd === cmd).map((c) => c.args);
  }

  /** Adds an item directly, as if created earlier. */
  seed(partial: Partial<Item> & { title: string }, dueAt: number | null = null, reminderStatus: Reminder["status"] = "scheduled") {
    const id = this.nextId++;
    const t = this.now() - 1000;
    const item: Item = {
      id,
      description: "",
      url: "",
      notes: "",
      priority: "medium",
      status: "active",
      state: "pending",
      createdAt: t,
      updatedAt: t,
      completedAt: null,
      reminder: dueAt === null ? null : this.reminder(dueAt, reminderStatus),
      ...partial,
    };
    this.items.push(item);
    this.history.set(id, [{ id: id * 100, reminderId: null, event: "created", detail: "", createdAt: t }]);
    return this.refreshState(item);
  }

  private reminder(dueAt: number, status: Reminder["status"] = "scheduled"): Reminder {
    return { id: this.nextId++, dueAt, status, attempts: 0, lastError: null, deliveredAt: null };
  }

  private refreshState(item: Item): Item {
    const r = item.reminder;
    item.state =
      item.status === "completed"
        ? "completed"
        : item.status === "archived"
          ? "archived"
          : r && r.status === "scheduled" && r.dueAt > this.now()
            ? "upcoming"
            : r
              ? "overdue"
              : "pending";
    return item;
  }

  /** Mirrors schedule::resolve: "now" or local midnight of the date. */
  private resolve(req: ReminderRequest): number | null {
    if (req.kind === "none") return null;
    if (req.kind === "now") return this.now();
    const d = parseIsoDate(req.date);
    const today = new Date();
    today.setHours(0, 0, 0, 0);
    if (!d || d < today) throw "Pick today or a later date.";
    return Math.floor(d.getTime() / 1000);
  }

  private find(id: unknown) {
    const item = this.items.find((i) => i.id === id);
    if (!item) throw "not found";
    return item;
  }

  private log(item: Item, event: string, detail = "") {
    const list = this.history.get(item.id) ?? [];
    list.unshift({ id: Math.random(), reminderId: item.reminder?.id ?? null, event, detail, createdAt: this.now() });
    this.history.set(item.id, list);
  }

  private validate(input: ItemInput) {
    if (!input.title.trim()) throw "Title is required.";
    if (input.url && !/^https?:\/\//.test(input.url.trim())) throw "Reference URL must start with http:// or https://.";
  }

  handle(cmd: string, args: Record<string, unknown>): unknown {
    this.calls.push({ cmd, args });
    const failure = this.failNext.get(cmd);
    if (failure !== undefined) {
      this.failNext.delete(cmd);
      throw failure;
    }
    const now = this.now();
    switch (cmd) {
      case "items_list":
        return this.items.map((i) => ({ ...this.refreshState(i) }));
      case "item_create": {
        const input = args.input as ItemInput;
        this.validate(input);
        const remindAt = this.resolve(args.remind as ReminderRequest);
        const item = this.seed({ ...input, title: input.title.trim() }, remindAt);
        return { ...item };
      }
      case "item_update": {
        const item = this.find(args.id);
        const input = args.input as ItemInput;
        this.validate(input);
        Object.assign(item, input, { updatedAt: now });
        this.log(item, "edited");
        return { ...this.refreshState(item) };
      }
      case "item_delete":
        this.find(args.id);
        this.items = this.items.filter((i) => i.id !== args.id);
        return null;
      case "item_set_status": {
        const item = this.find(args.id);
        const status = args.status as ItemStatus;
        if (status !== "active") item.reminder = null;
        item.status = status;
        item.completedAt = status === "completed" ? now : null;
        item.updatedAt = now;
        this.log(item, status === "active" ? "reopened" : status);
        return { ...this.refreshState(item) };
      }
      case "item_history":
        this.find(args.id);
        return this.history.get(args.id as number) ?? [];
      case "reminder_schedule": {
        const item = this.find(args.itemId);
        const dueAt = this.resolve(args.remind as ReminderRequest);
        if (dueAt === null) throw "Choose when to be reminded.";
        const event = item.reminder ? "rescheduled" : "scheduled";
        item.status = "active";
        item.completedAt = null;
        item.reminder = this.reminder(dueAt);
        item.updatedAt = now;
        this.log(item, event, String(dueAt));
        return { ...this.refreshState(item) };
      }
      case "reminder_mark_pending": {
        const item = this.find(args.itemId);
        item.reminder = null;
        item.status = "active";
        this.log(item, "marked_pending");
        return { ...this.refreshState(item) };
      }
      case "smtp_get":
        return this.smtp;
      case "smtp_save": {
        const { password, ...config } = args.input as SmtpInput;
        this.smtp = {
          ...config,
          hasPassword: password === "" ? false : password !== undefined || !!this.smtp?.hasPassword,
          updatedAt: now,
        };
        return this.smtp;
      }
      case "smtp_delete":
        this.smtp = null;
        return null;
      case "smtp_test":
        return null;
      case "plugin:opener|open_url":
        return null;
      default:
        throw new Error(`FakeBackend: unhandled command ${cmd}`);
    }
  }
}

export const HOUR = 3600;
export const DAY = 86400;
