import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { HistoryEntry, Item, ItemInput, ItemStatus, ReminderRequest, SmtpInput, SmtpView } from "./types";

/** Typed wrappers around the Rust commands in src-tauri/src/commands.rs. */
export const api = {
  listItems: () => invoke<Item[]>("items_list"),
  createItem: (input: ItemInput, remind: ReminderRequest) => invoke<Item>("item_create", { input, remind }),
  updateItem: (id: number, input: ItemInput) => invoke<Item>("item_update", { id, input }),
  deleteItem: (id: number) => invoke<void>("item_delete", { id }),
  setStatus: (id: number, status: ItemStatus) => invoke<Item>("item_set_status", { id, status }),
  history: (id: number) => invoke<HistoryEntry[]>("item_history", { id }),
  schedule: (itemId: number, remind: ReminderRequest) => invoke<Item>("reminder_schedule", { itemId, remind }),
  markPending: (itemId: number) => invoke<Item>("reminder_mark_pending", { itemId }),

  smtpGet: () => invoke<SmtpView | null>("smtp_get"),
  smtpSave: (input: SmtpInput) => invoke<SmtpView>("smtp_save", { input }),
  smtpDelete: () => invoke<void>("smtp_delete"),
  smtpTest: (input: SmtpInput) => invoke<void>("smtp_test", { input }),
};

/** Fired by the background scheduler whenever reminders are delivered. */
export function onRemindersChanged(cb: () => void): Promise<UnlistenFn> {
  return listen("reminders-changed", cb);
}

export function errorMessage(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return "Something went wrong";
}
