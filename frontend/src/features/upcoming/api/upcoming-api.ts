import type { LoaderFunctionArgs } from "react-router";

import { requestJson, withQuery } from "@/shared/lib/http";

export type UpcomingItem = {
  title: string;
  source_type: "ordinary_event" | "contract_occurrence";
  source_id: string;
  contract_id: string | null;
  occurrence_kind:
    | "free_trial_end"
    | "first_charge"
    | "billing"
    | "renewal"
    | "cancellation_deadline"
    | "cancellation_scheduled"
    | "service_end"
    | null;
  visual_kind:
    | "ordinary_event"
    | "deadline"
    | "billing"
    | "renewal"
    | "cancellation"
    | "contract_milestone";
  timezone_id: string;
  utc_at: string;
  action_state: "pending" | "completed" | "paid" | "renewed" | "cancellation_done";
  deep_link: string;
};

export type UpcomingPageData = {
  items: UpcomingItem[];
  days: number;
};

export async function upcomingPageLoader({
  request,
}: LoaderFunctionArgs): Promise<UpcomingPageData> {
  const url = new URL(request.url);
  const daysParam = Number.parseInt(url.searchParams.get("days") ?? "30", 10);
  const days = [7, 30, 90].includes(daysParam) ? daysParam : 30;
  const items = await requestJson<UpcomingItem[]>(withQuery("/upcoming", { days }), {
    signal: request.signal,
  });

  return { items, days };
}
