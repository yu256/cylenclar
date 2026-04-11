import { describe, expect, test } from "vitest";

import {
  buildOccurrenceDisplayGroups,
  formatOccurrenceDisplayGroupActionState,
  formatOccurrenceDisplayGroupLabel,
  resolveOccurrenceDisplayGroupLink,
} from "./occurrence-display";
import type { OccurrenceActionState, OccurrenceKind } from "../api/contracts-api";

type SampleOccurrence = {
  id: string;
  contractId: string | null;
  occurrenceKind: OccurrenceKind | null;
  occursAt: string;
  actionState: OccurrenceActionState;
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
    actionState: "pending",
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

describe("occurrence display helpers", () => {
  test("formats a merged billing and renewal pair for summary views", () => {
    const [group] = buildGroups([
      sampleOccurrence("billing", "billing", { actionState: "paid" }),
      sampleOccurrence("renewal", "renewal"),
    ]);

    expect(formatOccurrenceDisplayGroupLabel(group, (item) => item.occurrenceKind)).toBe(
      "請求・更新",
    );
    expect(formatOccurrenceDisplayGroupActionState(group, (item) => item.actionState)).toBe(
      "一部対応",
    );
    expect(
      resolveOccurrenceDisplayGroupLink(group, {
        getContractId: (item) => item.contractId,
        getDeepLink: (item) => item.deepLink,
      }),
    ).toBe("/contracts/contract-1");
  });

  test("formats a fully processed merged pair as paid and renewed", () => {
    const [group] = buildGroups([
      sampleOccurrence("billing", "billing", { actionState: "paid" }),
      sampleOccurrence("renewal", "renewal", { actionState: "renewed" }),
    ]);

    expect(formatOccurrenceDisplayGroupActionState(group, (item) => item.actionState)).toBe(
      "支払い・更新済み",
    );
  });
});
