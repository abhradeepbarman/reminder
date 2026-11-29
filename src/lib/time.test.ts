import { describe, expect, it } from "vitest";
import { PRESETS, addDaysIso, dayLabel, daysFromToday, isoDate, parseIsoDate } from "./time";

const ts = (y: number, m: number, d: number, h = 0, min = 0) => Math.floor(new Date(y, m - 1, d, h, min).getTime() / 1000);

describe("dayLabel / daysFromToday", () => {
  const now = ts(2026, 11, 29, 22, 30); // late evening
  it.each([
    [ts(2026, 11, 29, 0, 0), "today"],
    [ts(2026, 11, 29, 23, 59), "today"],
    [ts(2026, 11, 30, 0, 0), "tomorrow"],
    [ts(2026, 12, 2), "in 3 days"],
    [ts(2026, 11, 28, 23, 59), "yesterday"],
    [ts(2026, 11, 20), "9 days ago"],
  ])("%i → %s", (t, label) => {
    expect(dayLabel(t, now)).toBe(label);
  });

  it("counts calendar days, not 24h blocks", () => {
    // 23:30 → 00:10 next day is 40 minutes but one calendar day.
    expect(daysFromToday(ts(2026, 12, 1, 0, 10), ts(2026, 11, 30, 23, 30))).toBe(1);
  });

  it("is stable across month and year boundaries", () => {
    expect(daysFromToday(ts(2027, 1, 1), ts(2026, 12, 31, 12))).toBe(1);
    expect(daysFromToday(ts(2028, 3, 1), ts(2028, 2, 28))).toBe(2); // leap year
  });
});

describe("ISO date helpers", () => {
  it("formats local dates", () => {
    expect(isoDate(new Date(2027, 0, 5))).toBe("2027-01-05");
  });

  it("adds days across month ends", () => {
    const from = new Date(2026, 10, 29, 23, 59);
    expect(addDaysIso(0, from)).toBe("2026-11-29");
    expect(addDaysIso(1, from)).toBe("2026-11-30");
    expect(addDaysIso(3, from)).toBe("2026-12-02");
    expect(addDaysIso(33, from)).toBe("2027-01-01");
  });

  it("parses as local date and rejects invalid ones", () => {
    const d = parseIsoDate("2027-03-09")!;
    expect([d.getFullYear(), d.getMonth(), d.getDate(), d.getHours()]).toEqual([2027, 2, 9, 0]);
    expect(parseIsoDate("2027-02-30")).toBeNull();
    expect(parseIsoDate("09/03/2027")).toBeNull();
    expect(parseIsoDate("")).toBeNull();
  });
});

it("offers day-based presets", () => {
  expect(PRESETS.map((p) => [p.label, p.days])).toEqual([
    ["Tomorrow", 1],
    ["In 3 days", 3],
    ["In 7 days", 7],
  ]);
});
