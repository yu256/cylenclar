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
  const now = Date.now();
  const next = instants.reduce<number>((min, value) => {
    const at = value ? Date.parse(value) : NaN;
    return at > now ? Math.min(min, at) : min;
  }, Infinity);
  useEffect(() => {
    if (!enabled) return;
    let time = Date.now();
    const refresh = () => {
      if (!document.hidden) void revalidate();
    };
    const timer = setInterval(
      () => {
        const now = Date.now();
        if (
          (time < next && now >= next) ||
          zones
            .split(",")
            .some(
              (z) =>
                z &&
                utcToDateKeyInTimezone(new Date(time).toISOString(), z) !==
                  utcToDateKeyInTimezone(new Date(now).toISOString(), z),
            )
        )
          refresh();
        time = now;
      },
      Math.min(30000, Math.max(1000, next - Date.now())),
    );
    document.addEventListener("visibilitychange", refresh);
    return () => {
      clearInterval(timer);
      document.removeEventListener("visibilitychange", refresh);
    };
  }, [zones, next, enabled, revalidate]);
}
