/** When to remind; mirrors `ReminderRequest` in src-tauri/src/schedule.rs. */
export type ReminderRequest = { kind: "none" } | { kind: "now" } | { kind: "date"; date: string };

export type Priority = "low" | "medium" | "high" | "urgent";
export type ItemStatus = "active" | "completed" | "archived";
export type ItemState = "upcoming" | "overdue" | "pending" | "completed" | "archived";
export type ReminderStatus = "scheduled" | "sent" | "notified" | "failed";

export interface Reminder {
  id: number;
  dueAt: number;
  status: ReminderStatus;
  attempts: number;
  lastError: string | null;
  deliveredAt: number | null;
}

export interface Item {
  id: number;
  title: string;
  description: string;
  url: string;
  notes: string;
  priority: Priority;
  status: ItemStatus;
  state: ItemState;
  createdAt: number;
  updatedAt: number;
  completedAt: number | null;
  reminder: Reminder | null;
}

export interface ItemInput {
  title: string;
  description: string;
  url: string;
  notes: string;
  priority: Priority;
}

export interface HistoryEntry {
  id: number;
  reminderId: number | null;
  event: string;
  detail: string;
  createdAt: number;
}

export type SmtpSecurity = "starttls" | "tls" | "none";

export interface SmtpConfig {
  host: string;
  port: number;
  security: SmtpSecurity;
  username: string;
  fromAddress: string;
  fromName: string;
  recipient: string;
  enabled: boolean;
}

export interface SmtpView extends SmtpConfig {
  hasPassword: boolean;
  updatedAt: number;
}

export interface SmtpInput extends SmtpConfig {
  /** undefined keeps the stored password, "" clears it */
  password?: string;
}
