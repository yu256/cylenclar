import type { Collection, Charge } from "@/features/contracts";
import { detectUserTimezone } from "@/shared/lib/timezone";
import type { LoaderFunctionArgs } from "react-router";

import {
  buildMonthGrid,
  toDateKey,
  parseMonthKey,
  startOfCurrentMonth,
  toMonthKey,
} from "@/shared/lib/datetime";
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
  action_state?: "pending" | "completed";
  source?: Charge["source"] | null;
  renewal_deadline?: string | null;
  renewal_day_end?: boolean;
  price?: Charge["price"];
  is_overdue: boolean;
  timezone_id: string;
  time:
    | { kind: "date"; date: string; utc_at?: string }
    | { kind: "instant"; utc_at: string; zone: string };
  deep_link: string;
};

export type CalendarWindow = Collection<CalendarItem> & { next_window_at: string | null };

export type CalendarPageData = {
  items: CalendarItem[];
  issues: Collection<CalendarItem>["issues"];
  monthKey: string;
  selectedDayKey: string | null;
};

export async function calendarPageLoader({
  request,
}: LoaderFunctionArgs): Promise<CalendarPageData> {
  const url = new URL(request.url);
  const month = parseMonthKey(url.searchParams.get("month")) ?? startOfCurrentMonth();
  const first = buildMonthGrid(month)[0][0];
  const until = new Date(first);
  until.setDate(first.getDate() + 42);
  const result = await requestJson<Collection<CalendarItem>>(
    withQuery("/calendar", {
      from: toDateKey(first),
      until: toDateKey(until),
      zone: detectUserTimezone(),
    }),
    {
      signal: request.signal,
    },
  );

  return {
    ...result,
    monthKey: toMonthKey(month),
    selectedDayKey: url.searchParams.get("day"),
  };
}
