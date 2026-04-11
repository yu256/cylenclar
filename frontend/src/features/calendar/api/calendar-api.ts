import type { LoaderFunctionArgs } from "react-router";

import { monthRange, parseMonthKey, startOfCurrentMonth, toMonthKey } from "@/shared/lib/datetime";
import { requestJson, withQuery } from "@/shared/lib/http";

export type CalendarVisualKind =
  | "ordinary_event"
  | "deadline"
  | "billing"
  | "renewal"
  | "cancellation"
  | "contract_milestone";

export type CalendarItem = {
  calendar_item_id: string;
  source_type: "ordinary_event" | "contract_occurrence";
  source_id: string;
  contract_id: string | null;
  title: string;
  subtitle: string | null;
  occurrence_kind:
    | "free_trial_end"
    | "first_charge"
    | "billing"
    | "renewal"
    | "cancellation_deadline"
    | "cancellation_scheduled"
    | "service_end"
    | null;
  visual_kind: CalendarVisualKind;
  action_state: "pending" | "completed" | "paid" | "renewed" | "cancellation_done";
  timezone_id: string;
  utc_at: string;
  deep_link: string;
};

export type CalendarPageData = {
  items: CalendarItem[];
  monthKey: string;
  selectedDayKey: string | null;
};

export async function calendarPageLoader({
  request,
}: LoaderFunctionArgs): Promise<CalendarPageData> {
  const url = new URL(request.url);
  const month = parseMonthKey(url.searchParams.get("month")) ?? startOfCurrentMonth();
  const items = await requestJson<CalendarItem[]>(withQuery("/calendar", monthRange(month)), {
    signal: request.signal,
  });

  return {
    items,
    monthKey: toMonthKey(month),
    selectedDayKey: url.searchParams.get("day"),
  };
}
