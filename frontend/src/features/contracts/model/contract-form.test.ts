import { expect, test } from "vitest";
import type { Detail } from "../api/contracts-api";
import {
  draft,
  build,
  asMoney,
  integer,
  reconcile,
  moveFirst,
  fieldForIssue,
  changedFields,
  cycleForDate,
  changeRenewalDate,
  period,
  cadence,
} from "./contract-form";

test.each(["1.5", "1a", "0", "-1", "4294967296", ""])("rejects invalid interval %s", (v) => {
  expect(() => integer(v, "cycle")).toThrow();
});
test("amount input preserves decimal digits and validates grouping", () => {
  expect(asMoney({ amount: "1,234.50", currency: "USD" }, "price")).toEqual({
    amount: "1234.50",
    currency: "USD",
  });
  expect(() => asMoney({ amount: "12,00", currency: "JPY" }, "price")).toThrow("桁区切り");
});
test("untouched default does not require a date", () => {
  const d = draft(null);
  d.title = "Video";
  expect(build(d, null, false).command.terms?.billing).toEqual({ kind: "unspecified" });
  d.changedCycle = true;
  expect(() => build(d, null, true)).toThrow();
});
test("preview omits incomplete prices without changing save input", () => {
  const d = draft(null, "2027-01-30");
  d.title = "Video";
  d.price.amount = "1,";
  const result = build(d, null, true);
  expect(result.command.terms?.pricing).toBeNull();
  expect(result.command.terms?.billing.kind).toBe("recurring");
  expect(() => build(d, null, false)).toThrow();
});

test("a short month keeps the anchor, but moving to the tenth changes it", () => {
  const p = period({ kind: "months", every: 1, day: 30 });
  for (const [on, day] of [
    ["2027-02-28", 30],
    ["2027-03-10", 10],
  ] as const) {
    expect(cadence(cycleForDate(p, on), on, "cycle").day).toBe(day);
  }
});

test("preview identifies independent incomplete fields without dropping the billing date", () => {
  const d = draft(null, "2027-02-28");
  d.price.amount = "1,";
  d.limit = "before_renewal";
  d.days = "-1";
  const preview = build(d, null, true);
  expect(Object.keys(preview.errors).sort()).toEqual(["days", "price"]);
  expect(preview.command.terms?.billing.kind).toBe("recurring");
});

const contract = (): Detail => {
  const ongoing = { currency: "JPY", amount: "980" };
  const identity = { id: "video", title: "Video", version: 1 };
  const zone = "Asia/Tokyo";
  return {
    ...identity,
    notes: null,
    terms: {
      zone,
      start: null,
      service_end: null,
      trial: null,
      deadline: null,
      billing: {
        kind: "recurring",
        origin: { kind: "known_charge", on: "2026-12-15" },
        following: { cadence: { kind: "months", day: 15, every: 1 } },
      },
      renewal: { kind: "with_billing" },
      pricing: { ongoing, limited: [{ cycles: 1, price: { currency: "JPY", amount: "100" } }] },
    },
    summary: {
      ...identity,
      zone,
      as_of: "2027-01-01T00:00:00Z",
      local_today: "2027-01-01",
      state: "active",
      paused_since: null,
      cancel_on: null,
      service_end: null,
      next_charge: { kind: "scheduled", on: "2027-01-15", source: "recurring", price: ongoing },
      next_renewal: "2027-01-15",
      next_price_change: null,
      day_ends: [],
      next_deadline: null,
      renewal_deadline: null,
      remaining: { count: 0, subtotals: [], unpriced: 0, regular_unknown: false },
    },
    charges: [],
    reference_charges: [],
    cancellation: null,
    recurring_notice_enabled: true,
    suggested_pricing: { ongoing, limited: [] },
    restored_renewal: null,
  };
};
test("future changes do not reapply an introductory price, corrections retain the original terms", () => {
  const old = contract();
  expect(draft(old, "", true).limited).toEqual([]);
  expect(draft(old).limited[0].cycles).toBe("1");
  expect(build(draft(old), old, false).command.changes).toEqual({});
});
test("a lost save response distinguishes unchanged, applied and conflicting writes", () => {
  const old = contract();
  const next = { ...old, title: "New", version: 2, write_id: "mine" };
  const outcome = (current: Detail) => reconcile(current, old, "mine");
  expect(outcome(old)).toBe("retry");
  expect(outcome(next)).toBe("saved");
  const concurrent = { ...next, notes: "別端末", write_id: "other" };
  expect(outcome(concurrent)).toBe("conflict");
  expect(changedFields(old, concurrent)).toEqual(["サービス名", "メモ"]);
  expect(outcome({ ...old, summary: { ...old.summary, local_today: "2027-01-02" } })).toBe(
    "conflict",
  );
});

test("extending the trial preserves the provider's March 15 renewal", () => {
  const d = draft(contract());
  d.title = "Video";
  d.first = true;
  d.separate = true;
  d.on = "2027-02-01";
  d.following = "2027-03-15";
  const moved = { ...d, ...moveFirst(d, "2027-03-01") };
  expect(build(moved, null, false).command.terms?.billing).toMatchObject({
    origin: { on: "2027-03-01" },
    following: { first: "2027-03-15", cadence: { day: 15 } },
  });
  expect(() => build({ ...d, ...moveFirst(d, "2027-04-01") }, null, false)).toThrow();
});

test.each([
  ["command.confirmed_pricing.ongoing.amount", "price"],
  ["command.confirmed_pricing.limited[1].price.amount", "price1"],
  ["command.changes.billing.following.cadence.every", "cycle.every"],
  ["command.renewal.cadence.every", "renewCycle.every"],
  ["command.changes.renewal.cadence.month", "renewCycle.month"],
  ["command.terms.billing.following.cadence.day", "cycle.day"],
  ["command.cadence.day", "cycle.day"],
])("focuses the corresponding input for %s", (path, name) => {
  expect(fieldForIssue(path, draft(null))).toBe(name);
});

test.each(["independent", "none", "with_billing"] as const)(
  "keeps %s renewal across billing changes",
  (renewal) => {
    const d = draft(null, "2027-01-15");
    d.title = "Video";
    d.renewal = renewal;
    d.renewOn = "2027-07-01";
    const initial = build(d, null, false).command.terms?.renewal;
    for (const frequency of ["once", "unspecified", "recurring"] as const) {
      d.frequency = frequency;
      const expected =
        frequency !== "recurring" && renewal === "with_billing" ? { kind: "none" } : initial;
      for (const preview of [true, false])
        expect(build(d, null, preview).command.terms?.renewal).toEqual(expected);
    }
  },
);

test("changing to annual billing keeps only a genuinely separate second date", () => {
  const old = contract();
  const billing = old.terms.billing;
  if (billing.kind !== "recurring") throw new Error("Expected recurring billing");
  for (const first of [undefined, "2027-03-15"]) {
    if (first) billing.following.first = first;
    const d = draft(old);
    d.cycle = period({ kind: "years", every: 1 });
    const changes = build(d, old, false).command.changes;
    expect(changes).toEqual({
      billing: {
        ...billing,
        following: {
          ...billing.following,
          cadence: { kind: "years", every: 1, month: first ? 3 : 12, day: 15 },
        },
      },
    });
  }
});

test("removing a trial keeps only an accepted first charge", () => {
  const d = draft(null);
  d.title = "動画";
  d.trial = true;
  d.last = "2027-01-20";
  const removeTrial = (value: typeof d) =>
    build({ ...value, trial: false }, null, false).command.terms;
  expect(removeTrial(d)?.billing).toEqual({ kind: "unspecified" });
  expect(removeTrial({ ...d, ...moveFirst(d, "2027-01-21") })).toMatchObject({
    trial: null,
    billing: {
      kind: "recurring",
      origin: { kind: "first", on: "2027-01-21" },
      following: { cadence: { kind: "months", day: 21 } },
    },
  });
});

test.each([30, "end"] as const)(
  "monthly anchor %s survives a change to annual billing and back",
  (day) => {
    const on = "2027-02-28";
    const monthly = period({ kind: "months", day, every: 1 });
    const annual = { ...monthly, kind: "years", annualDay: "29" } as const;
    expect(cadence(annual, on, "cycle")).toEqual({ kind: "years", day: 29, month: 2, every: 1 });
    expect(cadence({ ...annual, kind: "months" }, on, "cycle")).toEqual({
      kind: "months",
      day,
      every: 1,
    });
  },
);

test.each([
  [
    { kind: "years", every: 1, month: 3, day: 15 },
    "2027-04-20",
    { kind: "years", every: 1, month: 4, day: 20 },
  ],
  [
    { kind: "years", every: 1, month: 2, day: 29 },
    "2027-02-28",
    { kind: "years", every: 1, month: 2, day: 29 },
  ],
  [{ kind: "months", every: 1, day: 30 }, "2027-02-28", { kind: "months", every: 1, day: 30 }],
  [
    { kind: "months", every: 1, day: "end" },
    "2027-02-28",
    { kind: "months", every: 1, day: "end" },
  ],
] as const)("independent renewal %o moved to %s", (old, on, expected) => {
  const d = draft(null, "2027-01-10");
  d.title = "Video";
  d.renewal = "independent";
  const next = { ...d, ...changeRenewalDate(period(old), on) };
  expect(build(next, null, false).command.terms?.renewal).toEqual({
    kind: "independent",
    first: on,
    cadence: expected,
  });
});
