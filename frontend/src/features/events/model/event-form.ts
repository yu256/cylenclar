import type { EventRecord } from "../api/events-api";
import { toDateKey, toInputDateTimeValue } from "@/shared/lib/datetime";
import { detectUserTimezone } from "@/shared/lib/timezone";

export type EventFormState = {
  title: string;
  description: string;
  event_kind: EventRecord["event_kind"];
  local_at: string;
  timezone_id: string;
  notification_minutes_before: string;
};

function minutesToSelectValue(minutes: number | null): string {
  return minutes == null ? "null" : String(minutes);
}

function defaultLocalAt() {
  const now = new Date();
  return `${toDateKey(now)}T09:00`;
}

export function createEventFormState(
  eventRecord: EventRecord | null,
  defaultDate: string | null,
): EventFormState {
  return {
    title: eventRecord?.title ?? "",
    description: eventRecord?.description ?? "",
    event_kind: eventRecord?.event_kind ?? "general",
    local_at:
      toInputDateTimeValue(eventRecord?.local_at) ||
      (defaultDate ? `${defaultDate}T09:00` : defaultLocalAt()),
    timezone_id: eventRecord?.timezone_id ?? detectUserTimezone(),
    notification_minutes_before: minutesToSelectValue(
      eventRecord?.notification_minutes_before ?? 1440,
    ),
  };
}
