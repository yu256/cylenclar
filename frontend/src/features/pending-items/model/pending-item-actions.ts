import type { BatchActionStateInput, PendingItem } from "../api/pending-items-api";

type PendingItemSelection = {
  items: PendingItem[];
};

export function actionableItems(item: PendingItemSelection) {
  return item.items.filter(
    (current) => current.source_type === "ordinary_event" && current.action_state === "pending",
  );
}

export function isBatchCompletable(item: PendingItemSelection) {
  return actionableItems(item).length > 0;
}

export function buildBatchActionStateInput(items: PendingItemSelection[]): BatchActionStateInput {
  return {
    events: items
      .flatMap(actionableItems)
      .map((item) => ({ event_id: item.source_id, action_state: "completed" })),
  };
}
