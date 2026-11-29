import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { nowSec } from "../lib/time";
import type { Item } from "../lib/types";
import { ItemCard, actionsFor } from "./ItemCard";

function item(over: Partial<Item> = {}): Item {
  return {
    id: 1,
    title: "Investigate memory leak",
    description: "Heap grows after each request",
    url: "https://github.com/org/repo/issues/42",
    notes: "",
    priority: "high",
    status: "active",
    state: "upcoming",
    createdAt: 0,
    updatedAt: 0,
    completedAt: null,
    reminder: { id: 9, dueAt: nowSec() + 3 * 86400, status: "scheduled", attempts: 0, lastError: null, deliveredAt: null },
    ...over,
  };
}

describe("actionsFor", () => {
  it.each([
    ["overdue", ["complete", "remind", "pending"]],
    ["upcoming", ["complete", "remind"]],
    ["pending", ["remind", "complete"]],
    ["completed", ["reopen", "archive"]],
    ["archived", ["reopen", "delete"]],
  ] as const)("%s → %j", (state, expected) => {
    expect(actionsFor(item({ state })).map((a) => a.action)).toEqual(expected);
  });
});

describe("ItemCard", () => {
  it("shows the item summary", () => {
    render(<ItemCard item={item()} onOpen={() => {}} onAction={() => {}} />);
    expect(screen.getByRole("heading", { name: "Investigate memory leak" })).toBeInTheDocument();
    expect(screen.getByText("Heap grows after each request")).toBeInTheDocument();
    expect(screen.getByText("high")).toBeInTheDocument();
    expect(screen.getByText("github.com")).toBeInTheDocument();
    expect(screen.getByText(/Reminds in 3 days/)).toBeInTheDocument();
  });

  it.each([
    ["sent", 0, "Email sent"],
    ["failed", 3, "Email failed"],
    ["notified", 0, "No email configured"],
    ["scheduled", 1, "Retrying email…"],
  ] as const)("overdue + %s shows %s", (status, attempts, label) => {
    const r = { id: 9, dueAt: nowSec() - 2 * 86400, status, attempts, lastError: null, deliveredAt: null };
    render(<ItemCard item={item({ state: "overdue", reminder: r })} onOpen={() => {}} onAction={() => {}} />);
    expect(screen.getByText(label)).toBeInTheDocument();
    expect(screen.getByText(/Due 2 days ago/)).toBeInTheDocument();
  });

  it("fires open and action callbacks separately", async () => {
    const onOpen = vi.fn();
    const onAction = vi.fn();
    const it = item({ state: "overdue" });
    render(<ItemCard item={it} onOpen={onOpen} onAction={onAction} />);
    await userEvent.click(screen.getByRole("button", { name: /Remind again/ }));
    expect(onAction).toHaveBeenCalledWith(it, "remind");
    expect(onOpen).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("heading", { name: it.title }));
    expect(onOpen).toHaveBeenCalledWith(it);
  });

  it("has no due label without a reminder", () => {
    render(<ItemCard item={item({ state: "pending", reminder: null, url: "" })} onOpen={() => {}} onAction={() => {}} />);
    expect(screen.queryByText(/Due|Reminds/)).toBeNull();
  });
});
