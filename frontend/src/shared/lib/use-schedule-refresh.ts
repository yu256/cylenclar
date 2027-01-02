import { useEffect } from "react";
import { useRevalidator } from "react-router";
import { utcToDateKeyInTimezone } from "@/shared/lib/datetime";

export function useScheduleRefresh(
  timezones: string[],
  instants: (string | null | undefined)[],
  enabled = true,
) {
  const { revalidate } = useRevalidator();
  const zones = [...new Set(timezones)].join(",");
  // A search or selection can render after a boundary but before the timer observes it.
  const times = instants.filter(Boolean).join(",");
  useEffect(() => {
    if (!enabled) return;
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
    function schedule(from: number) {
      const next = boundaries.find((at) => at > from) ?? Infinity;
      timer = setTimeout(
        () => {
          const now = Date.now();
          if (
            now >= next ||
            zoneIds.some(
              (zone) =>
                utcToDateKeyInTimezone(new Date(from).toISOString(), zone) !==
                utcToDateKeyInTimezone(new Date(now).toISOString(), zone),
            )
          )
            refresh();
          schedule(now);
        },
        Math.min(30000, Math.max(1000, next - from)),
      );
    }
    schedule(Date.now());
    document.addEventListener("visibilitychange", refresh);
    return () => {
      clearTimeout(timer);
      document.removeEventListener("visibilitychange", refresh);
    };
  }, [zones, times, enabled, revalidate]);
}
