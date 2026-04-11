import type { BatchActionStateInput, PendingItem } from "../api/pending-items-api";

type PendingItemSelection = {
  items: PendingItem[];
};

export function actionableItems(item: PendingItemSelection) {
  return item.items.filter((current) => current.action_state === "pending");
}

export function isBatchCompletable(item: PendingItemSelection) {
  return actionableItems(item).length > 0;
}

function completedOccurrenceActionState(item: PendingItem) {
  switch (item.occurrence_kind) {
    case "billing":
    case "first_charge":
      return "paid" as const;
    case "renewal":
      return "renewed" as const;
    case "cancellation_deadline":
    case "cancellation_scheduled":
    case "service_end":
      return "cancellation_done" as const;
    case "free_trial_end":
      return "completed" as const;
    case null:
      throw new Error("contract occurrence is missing occurrence_kind");
  }
}

export function buildBatchActionStateInput(items: PendingItemSelection[]): BatchActionStateInput {
  const input: BatchActionStateInput = {
    events: [],
    occurrences: [],
  };

  for (const item of items) {
    for (const current of actionableItems(item)) {
      if (current.source_type === "ordinary_event") {
        input.events.push({
          event_id: current.source_id,
          action_state: "completed",
        });
        continue;
      }

      if (!current.contract_id) {
        throw new Error("contract occurrence is missing contract_id");
      }

      input.occurrences.push({
        contract_id: current.contract_id,
        occurrence_id: current.source_id,
        action_state: completedOccurrenceActionState(current),
      });
    }
  }

  return input;
}
