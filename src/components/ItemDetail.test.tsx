import { screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { nowSec } from "../lib/time";
import { DAY } from "../test/fakeBackend";
import { renderApp } from "../test/renderApp";

describe("ItemDetail", () => {
  it("shows fields, delivery status and history, and opens the reference URL", async () => {
    const { backend, user } = await renderApp((b) => {
      const item = b.seed(
        {
          title: "Investigate flaky test",
          description: "Fails 1 in 10 runs",
          notes: "line 1\nline 2",
          url: "https://ci.example.com/run/7",
          priority: "urgent",
        },
        nowSec() - DAY,
        "failed",
      );
      item.reminder!.lastError = "email error: connection refused";
      b.history.get(item.id)!.unshift(
        { id: 2, reminderId: 1, event: "email_failed", detail: "connection refused", createdAt: nowSec() },
        { id: 3, reminderId: 1, event: "scheduled", detail: String(nowSec() - DAY), createdAt: nowSec() - 2 * DAY },
      );
    });
    await user.click(screen.getByRole("heading", { name: "Investigate flaky test" }));
    const d = screen.getByRole("dialog", { name: "Item" });

    expect(within(d).getByText("Fails 1 in 10 runs")).toBeInTheDocument();
    expect(within(d).getByText(/line 1\s+line 2/)).toBeInTheDocument();
    expect(within(d).getByText("Due yesterday")).toBeInTheDocument();
    expect(within(d).getByText("email error: connection refused")).toBeInTheDocument();
    expect(await within(d).findByText("Email delivery failed")).toBeInTheDocument();
    expect(within(d).getByText("Reminder scheduled")).toBeInTheDocument();
    expect(within(d).getByText(/^for /)).toBeInTheDocument();
    expect(within(d).getByText("Created")).toBeInTheDocument();

    // Due → quick actions plus Edit/Archive/Delete.
    for (const name of [/Done/, /Remind again/, /Pending/, "Edit", "Archive", "Delete"]) {
      expect(within(d).getByRole("button", { name })).toBeInTheDocument();
    }

    await user.click(within(d).getByRole("button", { name: /ci\.example\.com/ }));
    expect(backend.callsTo("plugin:opener|open_url")[0]).toMatchObject({ url: "https://ci.example.com/run/7" });
  });

  it("updates in place after an action", async () => {
    const { user } = await renderApp((b) => b.seed({ title: "x" }, nowSec() - DAY, "sent"));
    await user.click(screen.getByRole("heading", { name: "x" }));
    const d = screen.getByRole("dialog", { name: "Item" });
    await user.click(within(d).getByRole("button", { name: /Done/ }));
    expect(await within(d).findByRole("button", { name: /Reopen/ })).toBeInTheDocument();
    expect(await within(d).findByText("Marked completed")).toBeInTheDocument();
  });
});
