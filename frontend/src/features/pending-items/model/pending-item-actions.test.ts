import { describe, expect, test } from "vitest";

import {
  actionableItems,
  buildBatchActionStateInput,
  isBatchCompletable,
} from "./pending-item-actions";
import type { PendingItem } from "../api/pending-items-api";

function samplePendingItem(sourceId: string, overrides: Partial<PendingItem> = {}): PendingItem {
  return {
    title: "Sample",
    source_type: "ordinary_event",
    source_id: sourceId,
    contract_id: null,
    occurrence_kind: null,
    visual_kind: "ordinary_event",
    timezone_id: "Asia/Tokyo",
    utc_at: "2026-03-15T00:00:00Z",
    action_state: "pending",
    deep_link: `/events/${sourceId}`,
    is_overdue: false,
    ...overrides,
  };
}

describe("buildBatchActionStateInput", () => {
  test.each([
    {
      name: "maps a selected event to a completed event payload",
      items: [{ items: [samplePendingItem("event-1")] }],
      expected: {
        events: [{ event_id: "event-1", action_state: "completed" }],
        occurrences: [],
      },
    },
    {
      name: "flattens pending contract items and maps each completion state",
      items: [
        {
          items: [
            samplePendingItem("billing-1", {
              source_type: "contract_occurrence",
              contract_id: "contract-1",
              occurrence_kind: "billing",
              visual_kind: "billing",
              deep_link: "/contracts/contract-1/occurrences/billing-1",
            }),
            samplePendingItem("renewal-1", {
              source_type: "contract_occurrence",
              contract_id: "contract-1",
              occurrence_kind: "renewal",
              visual_kind: "renewal",
              deep_link: "/contracts/contract-1/occurrences/renewal-1",
            }),
          ],
        },
      ],
      expected: {
        events: [],
        occurrences: [
          {
            contract_id: "contract-1",
            occurrence_id: "billing-1",
            action_state: "paid",
          },
          {
            contract_id: "contract-1",
            occurrence_id: "renewal-1",
            action_state: "renewed",
          },
        ],
      },
    },
    {
      name: "ignores items that are already handled",
      items: [
        {
          items: [
            samplePendingItem("billing-1", {
              source_type: "contract_occurrence",
              contract_id: "contract-1",
              occurrence_kind: "billing",
              visual_kind: "billing",
              action_state: "paid",
              deep_link: "/contracts/contract-1/occurrences/billing-1",
            }),
          ],
        },
      ],
      expected: {
        events: [],
        occurrences: [],
      },
    },
  ])("$name", ({ items, expected }) => {
    expect(buildBatchActionStateInput(items)).toEqual(expected);
  });
});

describe("selection helpers", () => {
  test.each([
    {
      name: "returns the pending items inside a mixed row",
      item: {
        items: [
          samplePendingItem("event-1"),
          samplePendingItem("event-2", { action_state: "completed" }),
        ],
      },
      expectedIds: ["event-1"],
    },
    {
      name: "returns no actionable items when the row is fully handled",
      item: {
        items: [samplePendingItem("event-1", { action_state: "completed" })],
      },
      expectedIds: [],
    },
  ])("$name", ({ item, expectedIds }) => {
    expect(actionableItems(item).map((current) => current.source_id)).toEqual(expectedIds);
  });

  test.each([
    {
      name: "returns true when a row still has pending work",
      item: {
        items: [
          samplePendingItem("event-1"),
          samplePendingItem("event-2", { action_state: "completed" }),
        ],
      },
      expected: true,
    },
    {
      name: "returns false when a row is fully handled",
      item: {
        items: [samplePendingItem("event-1", { action_state: "completed" })],
      },
      expected: false,
    },
  ])("$name", ({ item, expected }) => {
    expect(isBatchCompletable(item)).toBe(expected);
  });
});
