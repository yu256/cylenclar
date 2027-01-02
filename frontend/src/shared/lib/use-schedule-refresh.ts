import { useEffect } from "react";
import { useRevalidator } from "react-router";
import { utcToDateKeyInTimezone } from "@/shared/lib/datetime";

export function useScheduleRefresh(
  requestedAt: number | undefined,
  timezones: string[],
  instants: (string | null | undefined)[],
) {
  const { revalidate } = useRevalidator();
  const zones = [...new Set(timezones)].join(",");
  // A search or selection can render after a boundary but before the timer observes it.
  const times = instants.filter(Boolean).join(",");
  useEffect(() => {
    if (requestedAt === undefined) return;
    const zoneIds = zones.split(",").filter(Boolean);
    const boundaries = times
      .split(",")
      .map(Date.parse)
      .filter(Number.isFinite)
      .sort((a, b) => a - b);
    const refresh = () => {
      if (!document.hidden) void revalidate();
    };
    let timer: ReturnType<typeof setTimeout>;
    // Include the time spent loading and rendering. Each new request starts
    // its own interval, so an already crossed boundary cannot trigger a loop.
    function check(from: number) {
      const now = Date.now();
      if (
        boundaries.some((at) => from < at && at <= now) ||
        zoneIds.some(
          (zone) =>
            utcToDateKeyInTimezone(new Date(from).toISOString(), zone) !==
            utcToDateKeyInTimezone(new Date(now).toISOString(), zone),
        )
      )
        refresh();
      const next = boundaries.find((at) => at > now) ?? Infinity;
      timer = setTimeout(() => check(now), Math.min(30000, Math.max(1000, next - now)));
    }
    check(requestedAt);
    document.addEventListener("visibilitychange", refresh);
    return () => {
      clearTimeout(timer);
      document.removeEventListener("visibilitychange", refresh);
    };
  }, [zones, times, requestedAt, revalidate]);
}
