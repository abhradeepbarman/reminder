import { useState } from "react";
import { fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { addDaysIso } from "../lib/time";
import { ReminderPicker, toRequest, type ReminderChoice } from "./ReminderPicker";

function Harness({ allowNone }: { allowNone?: boolean }) {
  const [value, setValue] = useState<ReminderChoice>({ kind: "days", days: 1 });
  return (
    <>
      <ReminderPicker value={value} onChange={setValue} allowNone={allowNone} />
      <output data-testid="req">{JSON.stringify(toRequest(value))}</output>
    </>
  );
}

const req = () => JSON.parse(screen.getByTestId("req").textContent!);

describe("toRequest", () => {
  it("maps each choice to the backend request", () => {
    expect(toRequest({ kind: "none" })).toEqual({ kind: "none" });
    expect(toRequest({ kind: "now" })).toEqual({ kind: "now" });
    expect(toRequest({ kind: "days", days: 3 })).toEqual({ kind: "date", date: addDaysIso(3) });
    expect(toRequest({ kind: "date", date: addDaysIso(0) })).toEqual({ kind: "date", date: addDaysIso(0) });
  });

  it("rejects missing, invalid and past dates", () => {
    expect(toRequest({ kind: "date", date: "" })).toBeNull();
    expect(toRequest({ kind: "date", date: "2027-02-30" })).toBeNull();
    expect(toRequest({ kind: "date", date: addDaysIso(-1) })).toBeNull();
  });
});

describe("ReminderPicker", () => {
  it("defaults to tomorrow and switches presets", async () => {
    render(<Harness />);
    expect(screen.getByRole("radio", { name: "Tomorrow" })).toHaveAttribute("aria-checked", "true");
    expect(req()).toEqual({ kind: "date", date: addDaysIso(1) });
    expect(screen.getByText(/Reminds you on/)).toBeInTheDocument();

    await userEvent.click(screen.getByRole("radio", { name: "In 7 days" }));
    expect(screen.getByRole("radio", { name: "Tomorrow" })).toHaveAttribute("aria-checked", "false");
    expect(req()).toEqual({ kind: "date", date: addDaysIso(7) });
  });

  it("offers Send now", async () => {
    render(<Harness />);
    await userEvent.click(screen.getByRole("radio", { name: "Send now" }));
    expect(req()).toEqual({ kind: "now" });
    expect(screen.getByText("The reminder email is sent right away.")).toBeInTheDocument();
  });

  it("supports picking a date and flags past dates", async () => {
    render(<Harness />);
    expect(screen.queryByLabelText("Reminder date")).toBeNull();
    await userEvent.click(screen.getByRole("radio", { name: "Pick a date…" }));
    const input = screen.getByLabelText("Reminder date") as HTMLInputElement;
    expect(input.value).toBe(addDaysIso(1));
    expect(input.min).toBe(addDaysIso(0));

    fireEvent.change(input, { target: { value: addDaysIso(10) } });
    expect(req()).toEqual({ kind: "date", date: addDaysIso(10) });

    fireEvent.change(input, { target: { value: addDaysIso(-2) } });
    expect(req()).toBeNull();
    expect(screen.getByText("Pick today or a later date.")).toBeInTheDocument();
  });

  it("only offers 'No reminder' when allowed", async () => {
    const { unmount } = render(<Harness />);
    expect(screen.queryByRole("radio", { name: "No reminder" })).toBeNull();
    unmount();
    render(<Harness allowNone />);
    await userEvent.click(screen.getByRole("radio", { name: "No reminder" }));
    expect(req()).toEqual({ kind: "none" });
    expect(screen.queryByText(/Reminds you/)).toBeNull();
  });
});
