import { act, screen, waitFor, within } from "@testing-library/react";
import { emit } from "@tauri-apps/api/event";
import { describe, expect, it } from "vitest";
import { addDaysIso, nowSec } from "../lib/time";
import { DAY } from "../test/fakeBackend";
import { renderApp } from "../test/renderApp";

const smtpConfigured = {
  host: "smtp.gmail.com",
  port: 587,
  security: "starttls" as const,
  username: "me@gmail.com",
  fromAddress: "me@gmail.com",
  fromName: "Reminder",
  recipient: "me@gmail.com",
  enabled: true,
  hasPassword: true,
  updatedAt: 0,
};

const tab = (name: RegExp) => screen.getByRole("navigation", { name: "Filter" }).querySelector<HTMLElement>(
  `button:nth-child(${["Due", "Upcoming", "Pending", "Completed", "Archived", "All"].findIndex((n) => name.test(n)) + 1})`,
)!;
const cards = () => screen.queryAllByRole("article");
const cardFor = (title: string) => screen.getByRole("heading", { name: title }).closest("article")! as HTMLElement;

describe("Dashboard", () => {
  it("shows an empty state and the email banner when SMTP is not set up", async () => {
    await renderApp();
    expect(await screen.findByText("No upcoming reminders.")).toBeInTheDocument();
    expect(screen.getByText(/Email reminders are off/)).toBeInTheDocument();
  });

  it("hides the banner when email is configured", async () => {
    await renderApp((b) => (b.smtp = smtpConfigured));
    await waitFor(() => expect(screen.queryByText(/Email reminders are off/)).toBeNull());
  });

  it("buckets items and opens on the Due tab when something is due", async () => {
    await renderApp((b) => {
      b.seed({ title: "due item" }, nowSec() - DAY, "sent");
      b.seed({ title: "upcoming item" }, nowSec() + 2 * DAY);
      b.seed({ title: "pending item" });
      b.seed({ title: "done item", status: "completed" });
      b.seed({ title: "archived item", status: "archived" });
    });
    await screen.findByRole("heading", { name: "due item" });
    expect(cards()).toHaveLength(1);
    expect(tab(/Due/)).toHaveClass("tab-active");

    const counts = Object.fromEntries(
      [...document.querySelectorAll(".stat")].map((s) => [
        s.querySelector(".stat-label")!.textContent,
        s.querySelector(".stat-count")!.textContent,
      ]),
    );
    expect(counts).toEqual({ "Due now": "1", Upcoming: "1", Pending: "1", Completed: "1" });
    expect(within(tab(/All/)).getByText("4")).toBeInTheDocument(); // archived excluded

    await act(() => tab(/Archived/).click());
    expect(screen.getByRole("heading", { name: "archived item" })).toBeInTheDocument();
    expect(cards()).toHaveLength(1);
  });

  it("creates an item with a date reminder", async () => {
    const { backend, user } = await renderApp();
    await user.click(screen.getAllByRole("button", { name: /New item/ })[0]);
    await user.type(screen.getByPlaceholderText("What do you want to revisit?"), "Read the RFC");
    await user.type(screen.getByPlaceholderText("https://…"), "https://example.com/rfc");
    await user.click(screen.getByRole("radio", { name: "urgent" }));
    await user.click(screen.getByRole("radio", { name: "In 3 days" }));
    await user.click(screen.getByRole("button", { name: "Create" }));

    const [args] = backend.callsTo("item_create");
    expect(args).toEqual({
      input: { title: "Read the RFC", description: "", url: "https://example.com/rfc", notes: "", priority: "urgent" },
      remind: { kind: "date", date: addDaysIso(3) },
    });
    expect(await screen.findByRole("heading", { name: "Read the RFC" })).toBeInTheDocument();
    expect(tab(/Upcoming/)).toHaveClass("tab-active");
    expect(screen.getByText("Reminds in 3 days")).toBeInTheDocument();
    expect(screen.getByText("Item created")).toBeInTheDocument();
  });

  it("creates an item and sends the reminder now", async () => {
    const { backend, user } = await renderApp();
    await user.click(screen.getAllByRole("button", { name: /New item/ })[0]);
    await user.type(screen.getByPlaceholderText("What do you want to revisit?"), "Ping Alex");
    await user.click(screen.getByRole("radio", { name: "Send now" }));
    await user.click(screen.getByRole("button", { name: "Create" }));
    expect(backend.callsTo("item_create")[0].remind).toEqual({ kind: "now" });
    expect(await screen.findByText("Item created, sending reminder now")).toBeInTheDocument();
    expect(tab(/Due/)).toHaveClass("tab-active");
  });

  it("creates an item without a reminder", async () => {
    const { backend, user } = await renderApp();
    await user.click(screen.getAllByRole("button", { name: /New item/ })[0]);
    await user.type(screen.getByPlaceholderText("What do you want to revisit?"), "Someday");
    await user.click(screen.getByRole("radio", { name: "No reminder" }));
    await user.click(screen.getByRole("button", { name: "Create" }));
    expect(backend.callsTo("item_create")[0].remind).toEqual({ kind: "none" });
    expect(await screen.findByRole("heading", { name: "Someday" })).toBeInTheDocument();
    expect(tab(/Pending/)).toHaveClass("tab-active");
  });

  it("shows backend validation errors in the form and keeps it open", async () => {
    const { backend, user } = await renderApp();
    await user.click(screen.getAllByRole("button", { name: /New item/ })[0]);
    await user.type(screen.getByPlaceholderText("What do you want to revisit?"), "Bad url");
    await user.type(screen.getByPlaceholderText("https://…"), "ftp://x");
    await user.click(screen.getByRole("button", { name: "Create" }));
    await waitFor(() => expect(backend.callsTo("item_create")).toHaveLength(1));
    expect(await screen.findByText(/must start with http/)).toBeInTheDocument();
    expect(screen.getByRole("dialog", { name: "New item" })).toBeInTheDocument();
  });

  it("blocks creating with a past custom date", async () => {
    const { backend, user } = await renderApp();
    await user.click(screen.getAllByRole("button", { name: /New item/ })[0]);
    await user.type(screen.getByPlaceholderText("What do you want to revisit?"), "x");
    await user.click(screen.getByRole("radio", { name: "Pick a date…" }));
    const date = screen.getByLabelText("Reminder date");
    await act(async () => {
      const { fireEvent } = await import("@testing-library/react");
      fireEvent.change(date, { target: { value: addDaysIso(-1) } });
    });
    expect(screen.getByText("Pick today or a later date.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Create" }));
    expect(backend.callsTo("item_create")).toHaveLength(0);
    expect(screen.getByRole("dialog", { name: "New item" })).toBeInTheDocument();
  });

  it("handles a due reminder: Done", async () => {
    const { backend, user } = await renderApp((b) => b.seed({ title: "due" }, nowSec() - DAY, "sent"));
    await user.click(within(cardFor("due")).getByRole("button", { name: /Done/ }));
    expect(backend.callsTo("item_set_status")).toEqual([{ id: 1, status: "completed" }]);
    expect(await screen.findByText("Marked as done")).toBeInTheDocument();
    await user.click(tab(/Completed/));
    expect(screen.getByRole("heading", { name: "due" })).toBeInTheDocument();
  });

  it("handles a due reminder: Pending", async () => {
    const { backend, user } = await renderApp((b) => b.seed({ title: "due" }, nowSec() - DAY, "sent"));
    await user.click(within(cardFor("due")).getByRole("button", { name: /Pending/ }));
    expect(backend.callsTo("reminder_mark_pending")).toEqual([{ itemId: 1 }]);
    await user.click(tab(/Pending/));
    expect(screen.getByRole("heading", { name: "due" })).toBeInTheDocument();
  });

  it("handles a due reminder: Remind again (repeat until done)", async () => {
    const { backend, user } = await renderApp((b) => b.seed({ title: "due" }, nowSec() - DAY, "sent"));
    await user.click(within(cardFor("due")).getByRole("button", { name: /Remind again/ }));
    const dialog = screen.getByRole("dialog", { name: "Remind me again" });
    await user.click(within(dialog).getByRole("radio", { name: "In 7 days" }));
    await user.click(within(dialog).getByRole("button", { name: "Schedule reminder" }));
    expect(backend.callsTo("reminder_schedule")).toEqual([{ itemId: 1, remind: { kind: "date", date: addDaysIso(7) } }]);
    expect(await screen.findByText("Reminder scheduled")).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).toBeNull();
    await user.click(tab(/Upcoming/));
    expect(screen.getByText("Reminds in 7 days")).toBeInTheDocument();
  });

  it("can send a reminder again immediately", async () => {
    const { backend, user } = await renderApp((b) => b.seed({ title: "later" }, nowSec() + 3 * DAY));
    await user.click(within(cardFor("later")).getByRole("button", { name: /Reschedule/ }));
    await user.click(screen.getByRole("radio", { name: "Send now" }));
    await user.click(screen.getByRole("button", { name: "Send now" }));
    expect(backend.callsTo("reminder_schedule")[0].remind).toEqual({ kind: "now" });
    expect(await screen.findByText("Sending reminder now")).toBeInTheDocument();
  });

  it("shows action errors as a toast", async () => {
    const { user } = await renderApp((b) => {
      b.seed({ title: "due" }, nowSec() - DAY, "sent");
      b.failNext.set("item_set_status", "database error: disk full");
    });
    await user.click(within(cardFor("due")).getByRole("button", { name: /Done/ }));
    expect(await screen.findByText("database error: disk full")).toBeInTheDocument();
    expect(cardFor("due")).toBeInTheDocument();
  });

  it("searches across title, description, notes and URL", async () => {
    const { user } = await renderApp((b) => {
      b.seed({ title: "alpha", notes: "needle in notes" });
      b.seed({ title: "beta", url: "https://needle.dev" });
      b.seed({ title: "gamma" });
    });
    await user.click(tab(/Pending/));
    expect(cards()).toHaveLength(3);
    await user.type(screen.getByPlaceholderText("Search items"), "NEEDLE");
    expect(cards().map((c) => within(c).getByRole("heading").textContent)).toEqual(
      expect.arrayContaining(["alpha", "beta"]),
    );
    expect(cards()).toHaveLength(2);
    await user.clear(screen.getByPlaceholderText("Search items"));
    await user.type(screen.getByPlaceholderText("Search items"), "zzz");
    expect(screen.getByText("No items match your search.")).toBeInTheDocument();
  });

  it("refreshes when the scheduler delivers reminders", async () => {
    const { backend } = await renderApp((b) => b.seed({ title: "soon" }, nowSec() + DAY));
    const before = backend.callsTo("items_list").length;
    await act(() => emit("reminders-changed"));
    await waitFor(() => expect(backend.callsTo("items_list").length).toBeGreaterThan(before));
  });

  it("deletes via the detail view after confirmation", async () => {
    const { backend, user } = await renderApp((b) => b.seed({ title: "trash me" }));
    await user.click(tab(/Pending/));
    await user.click(screen.getByRole("heading", { name: "trash me" }));
    const detail = screen.getByRole("dialog", { name: "Item" });
    await user.click(within(detail).getByRole("button", { name: "Delete" }));

    // Cancel keeps it.
    await user.click(within(screen.getByRole("dialog", { name: "Delete item" })).getByRole("button", { name: "Cancel" }));
    expect(backend.callsTo("item_delete")).toHaveLength(0);
    expect(screen.getByRole("dialog", { name: "Item" })).toBeInTheDocument();

    await user.click(within(detail).getByRole("button", { name: "Delete" }));
    await user.click(within(screen.getByRole("dialog", { name: "Delete item" })).getByRole("button", { name: "Delete" }));
    expect(backend.callsTo("item_delete")).toEqual([{ id: 1 }]);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(screen.queryByRole("heading", { name: "trash me" })).toBeNull();
  });

  it("Escape closes only the top-most dialog", async () => {
    const { user } = await renderApp((b) => b.seed({ title: "x" }));
    await user.click(tab(/Pending/));
    await user.click(screen.getByRole("heading", { name: "x" }));
    await user.click(within(screen.getByRole("dialog", { name: "Item" })).getByRole("button", { name: "Delete" }));
    expect(screen.getByRole("dialog", { name: "Delete item" })).toBeInTheDocument();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog", { name: "Delete item" })).toBeNull();
    expect(screen.getByRole("dialog", { name: "Item" })).toBeInTheDocument();
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("edits an item from the detail view and returns to it", async () => {
    const { backend, user } = await renderApp((b) => b.seed({ title: "old title" }, nowSec() + DAY));
    await user.click(screen.getByRole("heading", { name: "old title" }));
    await user.click(within(screen.getByRole("dialog", { name: "Item" })).getByRole("button", { name: "Edit" }));
    const title = screen.getByDisplayValue("old title");
    await user.clear(title);
    await user.type(title, "new title");
    expect(screen.queryByText("Remind me")).toBeNull(); // reminder is changed via Reschedule
    await user.click(screen.getByRole("button", { name: "Save changes" }));
    expect(backend.callsTo("item_update")[0]).toMatchObject({ id: 1, input: { title: "new title" } });
    const detail = await screen.findByRole("dialog", { name: "Item" });
    expect(within(detail).getByRole("heading", { name: "new title" })).toBeInTheDocument();
  });

  it("completed items can be reopened and archived ones restored", async () => {
    const { backend, user } = await renderApp((b) => {
      b.seed({ title: "done", status: "completed" });
      b.seed({ title: "old", status: "archived" });
    });
    await user.click(tab(/Completed/));
    await user.click(within(cardFor("done")).getByRole("button", { name: /Reopen/ }));
    await user.click(tab(/Archived/));
    await user.click(within(cardFor("old")).getByRole("button", { name: /Restore/ }));
    expect(backend.callsTo("item_set_status")).toEqual([
      { id: 1, status: "active" },
      { id: 2, status: "active" },
    ]);
  });
});
