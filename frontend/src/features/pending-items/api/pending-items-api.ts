import type { LoaderFunctionArgs } from "react-router";

import type { OccurrenceActionState, OccurrenceKind } from "@/features/contracts";
import type { EventActionState } from "@/features/events";
import { requestJson, withQuery } from "@/shared/lib/http";

export type PendingItem = {
  title: string;
  source_type: "ordinary_event" | "contract_occurrence";
  source_id: string;
  contract_id: string | null;
  occurrence_kind: OccurrenceKind | null;
  visual_kind:
    | "ordinary_event"
    | "deadline"
    | "billing"
    | "renewal"
    | "cancellation"
    | "contract_milestone";
  timezone_id: string;
  utc_at: string;
  action_state: EventActionState | OccurrenceActionState;
  deep_link: string;
  is_overdue: boolean;
};

export type PendingItemsDayRange = "7" | "30" | "all";
export type PendingItemsStatus = "pending" | "all";

export type PendingItemsPageData = {
  items: PendingItem[];
  days: PendingItemsDayRange;
  status: PendingItemsStatus;
};

export type BatchActionStateInput = {
  events: Array<{
    event_id: string;
    action_state: EventActionState;
  }>;
  occurrences: Array<{
    contract_id: string;
    occurrence_id: string;
    action_state: OccurrenceActionState;
  }>;
};

export type BatchActionStateResult = {
  source_type: PendingItem["source_type"];
  source_id: string;
  ok: boolean;
  error?: string;
};

export function buildPendingItemsQuery(days: PendingItemsDayRange, status: PendingItemsStatus) {
  const query: Record<string, string | number> = {
    status,
  };

  if (days === "7") {
    query.days_behind = 7;
    query.days_ahead = 7;
  } else if (days === "30") {
    query.days_behind = 30;
    query.days_ahead = 30;
  } else {
    query.all = "true";
  }

  return query;
}

export async function pendingItemsPageLoader({
  request,
}: LoaderFunctionArgs): Promise<PendingItemsPageData> {
  const url = new URL(request.url);

  const daysParam = url.searchParams.get("days");
  const statusParam = url.searchParams.get("status");
  const days: PendingItemsDayRange =
    daysParam === "7" || daysParam === "30" || daysParam === "all" ? daysParam : "30";
  const status: PendingItemsStatus = statusParam === "all" ? "all" : "pending";
  const query = buildPendingItemsQuery(days, status);

  const items = await requestJson<PendingItem[]>(withQuery("/pending-items", query), {
    signal: request.signal,
  });

  return { items, days, status };
}

export async function batchUpdateActionStates(input: BatchActionStateInput) {
  return requestJson<BatchActionStateResult[]>("/action-states/batch", {
    method: "PATCH",
    body: JSON.stringify(input),
  });
}
