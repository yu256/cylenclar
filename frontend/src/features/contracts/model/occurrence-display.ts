import type { CalendarItem } from "@/features/calendar";
import {
  formatDualTimezoneLabel,
  formatViewerLocalTime,
  utcToDateKeyInTimezone,
} from "@/shared/lib/datetime";
import { detectUserTimezone, formatTimezoneShortLabel } from "@/shared/lib/timezone";
import { money, formatOccurrenceKindLabel, type OccurrenceKind } from "../api/contracts-api";

export type OccurrenceDisplayGroup<T> = {
  id: string;
  kind: "single" | "billing_renewal";
  items: T[];
};

type GroupOptions<T> = {
  getId: (item: T) => string;
  getContractId: (item: T) => string | null | undefined;
  getOccurrenceKind: (item: T) => OccurrenceKind | null;
  getOccursAtKey: (item: T) => string;
};

export function buildOccurrenceDisplayGroups<T>(
  items: T[],
  options: GroupOptions<T>,
): OccurrenceDisplayGroup<T>[] {
  const groups: OccurrenceDisplayGroup<T>[] = [];
  const byDay = new Map<string, OccurrenceDisplayGroup<T>>();
  for (const item of items) {
    const contract = options.getContractId(item);
    const kind = options.getOccurrenceKind(item);
    const group: OccurrenceDisplayGroup<T> = {
      id: options.getId(item),
      kind: "single",
      items: [item],
    };
    if (contract && (kind === "renewal" || kind === "billing" || kind === "first_charge")) {
      const key = contract + "/" + options.getOccursAtKey(item);
      const pair = byDay.get(key);
      if (
        pair &&
        (options.getOccurrenceKind(pair.items[0]) === "renewal") !== (kind === "renewal")
      ) {
        pair.kind = "billing_renewal";
        if (kind === "renewal") pair.items.push(item);
        else pair.items.unshift(item);
        byDay.delete(key);
        continue;
      }
      byDay.set(key, group);
    }
    groups.push(group);
  }
  return groups;
}

// Keep standalone deadlines until the associated renewal is loaded, even across pages.
export function contractHistoryRows<
  T extends Pick<CalendarItem, "time" | "occurrence_kind" | "renewal_deadline">,
>(rows: T[], today: string) {
  const upcoming = rows.filter(
    ({ time }) =>
      (time.kind === "date" ? time.date : utcToDateKeyInTimezone(time.utc_at, time.zone)) >= today,
  );
  const linked = new Set(
    upcoming.flatMap((row) => (row.renewal_deadline ? [row.renewal_deadline] : [])),
  );
  return upcoming.filter(
    (row) =>
      row.occurrence_kind !== "cancellation_deadline" ||
      !row.time.utc_at ||
      !linked.has(row.time.utc_at),
  );
}

export function deadlineDay(at: string, zone: string, dayEnd: boolean) {
  return utcToDateKeyInTimezone(dayEnd ? new Date(Date.parse(at) - 1).toISOString() : at, zone);
}

export function formatOccurrenceTime(
  { time, timezone_id }: Pick<CalendarItem, "time" | "timezone_id">,
  viewer: string,
  withDate = false,
) {
  if (time.kind === "instant")
    return formatDualTimezoneLabel(
      time.utc_at,
      timezone_id,
      viewer,
      withDate || timezone_id !== viewer,
    );
  return time.utc_at ? formatDeadline(time.utc_at, timezone_id, true, viewer) : time.date;
}

export function formatDeadline(
  at: string,
  zone: string,
  dayEnd: boolean,
  viewer = detectUserTimezone(),
) {
  if (!dayEnd) return formatDualTimezoneLabel(at, zone, viewer, true);
  const last = deadlineDay(at, zone, true) + "まで";
  if (viewer === zone) return last;
  const local = utcToDateKeyInTimezone(at, viewer) + " " + formatViewerLocalTime(at, viewer);
  return (
    last +
    "（" +
    formatTimezoneShortLabel(zone) +
    "） → " +
    local +
    " " +
    formatTimezoneShortLabel(viewer)
  );
}

export function formatOccurrenceDisplayGroupLabel(
  group: OccurrenceDisplayGroup<
    Pick<
      CalendarItem,
      | "occurrence_kind"
      | "source"
      | "price"
      | "renewal_deadline"
      | "renewal_day_end"
      | "timezone_id"
    >
  >,
) {
  const item = group.items[0];
  if (!item.occurrence_kind) return "";
  const label =
    item.source === "settlement"
      ? "最終精算"
      : item.source === "once"
        ? "単発請求"
        : formatOccurrenceKindLabel(item.occurrence_kind);
  const renewal = group.items.find((row) => row.renewal_deadline);
  return [
    label + (group.kind === "billing_renewal" ? "・更新" : ""),
    item.source && money(item.price ?? null),
    renewal?.renewal_deadline &&
      "更新の解約期限 " +
        formatDeadline(renewal.renewal_deadline, renewal.timezone_id, !!renewal.renewal_day_end),
  ]
    .filter(Boolean)
    .join("　");
}

export function resolveOccurrenceDisplayGroupLink<T>(
  group: OccurrenceDisplayGroup<T>,
  options: {
    getContractId: (item: T) => string | null | undefined;
    getDeepLink: (item: T) => string;
  },
) {
  const firstItem = group.items[0];
  if (group.kind !== "billing_renewal") {
    return options.getDeepLink(firstItem);
  }

  const contractId = options.getContractId(firstItem);
  return contractId ? `/contracts/${contractId}` : options.getDeepLink(firstItem);
}
