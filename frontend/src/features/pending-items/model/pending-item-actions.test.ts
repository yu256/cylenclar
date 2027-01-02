import { expect, test } from "vitest";
import { buildBatchActionStateInput } from "./pending-item-actions";
import type { PendingItem } from "../api/pending-items-api";
test("only pending ordinary events can be completed", () => {
  const event: PendingItem = {
    calendar_item_id: "oe:1",
    source_id: "1",
    source_type: "ordinary_event",
    contract_id: null,
    title: "予定",
    subtitle: null,
    visual_kind: "ordinary_event",
    time: { kind: "instant", utc_at: "2027-01-02T00:00:00Z", zone: "Asia/Tokyo" },
    timezone_id: "Asia/Tokyo",
    action_state: "pending",
    occurrence_kind: null,
    deep_link: "/events/1",
    is_overdue: false,
  };
  const items: PendingItem[] = [
    event,
    { ...event, source_id: "2", action_state: "completed" },
    {
      ...event,
      source_type: "contract_occurrence",
      contract_id: "c",
      occurrence_kind: "cancellation_scheduled",
      source_id: "3",
      action_state: undefined,
    },
  ];
  expect(buildBatchActionStateInput([{ items }])).toEqual({
    events: [{ event_id: "1", action_state: "completed" }],
  });
});
