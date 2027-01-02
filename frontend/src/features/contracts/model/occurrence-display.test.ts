import { describe, expect, test } from "vitest";

import {
  buildOccurrenceDisplayGroups,
  contractHistoryRows,
  formatOccurrenceTime,
  formatOccurrenceDisplayGroupLabel,
  resolveOccurrenceDisplayGroupLink,
} from "./occurrence-display";
import type { OccurrenceKind } from "../api/contracts-api";

type SampleOccurrence = {
  id: string;
  contractId: string | null;
  occurrenceKind: OccurrenceKind | null;
  occursAt: string;

  deepLink: string;
};

function sampleOccurrence(
  id: string,
  occurrenceKind: OccurrenceKind | null,
  overrides: Partial<SampleOccurrence> = {},
): SampleOccurrence {
  return {
    id,
    contractId: "contract-1",
    occurrenceKind,
    occursAt: "2026-03-15T00:00:00Z",

    deepLink: `/contracts/contract-1/occurrences/${id}`,
    ...overrides,
  };
}

function buildGroups(items: SampleOccurrence[]) {
  return buildOccurrenceDisplayGroups(items, {
    getId: (item) => item.id,
    getContractId: (item) => item.contractId,
    getOccurrenceKind: (item) => item.occurrenceKind,
    getOccursAtKey: (item) => item.occursAt,
  });
}

describe("buildOccurrenceDisplayGroups", () => {
  test.each([
    {
      name: "merges adjacent billing and renewal for the same contract and time",
      items: [
        sampleOccurrence("billing", "billing"),
        sampleOccurrence("renewal", "renewal"),
        sampleOccurrence("next", "billing", { occursAt: "2026-04-15T00:00:00Z" }),
      ],
      expected: [
        {
          kind: "billing_renewal",
          itemIds: ["billing", "renewal"],
        },
        {
          kind: "single",
          itemIds: ["next"],
        },
      ],
    },
    {
      name: "keeps occurrences separate when the contract differs",
      items: [
        sampleOccurrence("billing", "billing"),
        sampleOccurrence("renewal", "renewal", { contractId: "contract-2" }),
      ],
      expected: [
        {
          kind: "single",
          itemIds: ["billing"],
        },
        {
          kind: "single",
          itemIds: ["renewal"],
        },
      ],
    },
    {
      name: "keeps occurrences separate when the timestamp differs",
      items: [
        sampleOccurrence("billing", "billing"),
        sampleOccurrence("renewal", "renewal", { occursAt: "2026-03-16T00:00:00Z" }),
      ],
      expected: [
        {
          kind: "single",
          itemIds: ["billing"],
        },
        {
          kind: "single",
          itemIds: ["renewal"],
        },
      ],
    },
  ])("$name", ({ items, expected }) => {
    const actual = buildGroups(items);

    expect(
      actual.map((group) => ({
        kind: group.kind,
        itemIds: group.items.map((item) => item.id),
      })),
    ).toEqual(expected);
  });
});

test("merges a renewal across an unrelated item and retains the billing row first", () => {
  const [group, other] = buildGroups([
    sampleOccurrence("renew", "renewal"),
    sampleOccurrence("deadline", "cancellation_deadline"),
    sampleOccurrence("bill", "billing"),
  ]);
  expect(group.items.map((i) => i.id)).toEqual(["bill", "renew"]);
  expect(other.id).toBe("deadline");
  const rows = group.items.map((i) => ({
    occurrence_kind: i.occurrenceKind,
    timezone_id: "Asia/Tokyo",
  }));
  expect(formatOccurrenceDisplayGroupLabel({ ...group, items: rows })).toBe("請求・更新");
  expect(
    formatOccurrenceDisplayGroupLabel({
      ...group,
      items: [{ ...rows[0], source: "once", price: { amount: "980", currency: "JPY" } }, rows[1]],
    }),
  ).toBe("単発請求・更新　980円");
  expect(
    resolveOccurrenceDisplayGroupLink(group, {
      getContractId: (i) => i.contractId,
      getDeepLink: (i) => i.deepLink,
    }),
  ).toBe("/contracts/contract-1");
});

test("history keeps the cutoff until its renewal arrives on the next page", () => {
  const utc_at = "2027-02-28T15:00:00Z";
  const deadline = {
    occurrence_kind: "cancellation_deadline",
    time: { kind: "date", date: "2027-02-28", utc_at },
  } as const;
  const renewal = {
    occurrence_kind: "renewal",
    time: { kind: "date", date: "2027-03-01" },
    renewal_deadline: utc_at,
  } as const;
  const earlier = {
    ...deadline,
    time: { kind: "instant", utc_at: "2027-02-28T09:00:00Z", zone: "Asia/Tokyo" },
  } as const;
  expect(contractHistoryRows([earlier, deadline], "2027-02-28")).toEqual([earlier, deadline]);
  expect(contractHistoryRows([earlier, deadline, renewal], "2027-02-28")).toEqual([
    earlier,
    renewal,
  ]);
});

test("expanded pages advance with the contract day and keep today's local midnight", () => {
  const charge = {
    occurrence_kind: "billing",
    time: { kind: "date", date: "2027-02-28" },
  } as const;
  const cutoff = {
    occurrence_kind: "cancellation_deadline",
    time: { kind: "instant", utc_at: "2027-02-28T15:00:00Z", zone: "Asia/Tokyo" },
  } as const;
  const lastDay = { ...cutoff, time: { ...charge.time, utc_at: cutoff.time.utc_at } } as const;
  const next = { ...charge, time: { kind: "date", date: "2027-03-30" } } as const;
  expect(contractHistoryRows([charge, lastDay, cutoff, next], "2027-03-01")).toEqual([
    cutoff,
    next,
  ]);
});

test("a last day shows the cutoff abroad without turning ordinary dates into instants", () => {
  const timezone_id = "Asia/Tokyo";
  const viewer = "America/Los_Angeles";
  const utc_at = "2027-01-08T15:00:00Z";
  const date = { kind: "date", date: "2027-01-08" } as const;
  const cutoff = { time: { ...date, utc_at }, timezone_id };
  expect(formatOccurrenceTime(cutoff, timezone_id)).toBe("2027-01-08まで");
  expect(formatOccurrenceTime(cutoff, viewer)).toBe("2027-01-08まで（JST） → 2027-01-08 07:00 PT");
  expect(formatOccurrenceTime({ time: date, timezone_id }, viewer)).toBe("2027-01-08");
  expect(
    formatOccurrenceTime(
      { time: { kind: "instant", zone: timezone_id, utc_at }, timezone_id },
      timezone_id,
      true,
    ),
  ).toBe("2027-01-09 00:00（JST）");
});
