import type { CalendarItem, CalendarWindow } from "@/features/calendar";
import type { LoaderFunctionArgs } from "react-router";

import { requestJson, withQuery } from "@/shared/lib/http";

export type UpcomingItem = CalendarItem;
export type UpcomingPageData = CalendarWindow & {
  requestedAt: number;
  days: number;
};

export async function upcomingPageLoader({
  request,
}: LoaderFunctionArgs): Promise<UpcomingPageData> {
  const url = new URL(request.url);
  const daysParam = Number.parseInt(url.searchParams.get("days") ?? "30", 10);
  const days = [7, 30, 90].includes(daysParam) ? daysParam : 30;
  const requestedAt = Date.now();
  const result = await requestJson<CalendarWindow>(withQuery("/upcoming", { days }), {
    signal: request.signal,
  });

  return { ...result, requestedAt, days };
}
