import type { LoaderFunctionArgs } from "react-router";

import { requestJson } from "@/shared/lib/http";

export {
  formatNotificationMinutesLabel,
  isPresetValue,
  notificationMinutesPresets,
  type NotificationMinutesOption,
} from "@/shared/lib/notification";

export type EventKind =
  | "meeting"
  | "appointment"
  | "reminder"
  | "deadline"
  | "anniversary"
  | "travel"
  | "general";

export type EventActionState = "pending" | "completed";

export type EventRecord = {
  id: string;
  title: string;
  description: string | null;
  event_kind: EventKind;
  local_at: string;
  timezone_id: string;
  notification_minutes_before: number | null;
  action_state: EventActionState;
  created_at: string;
  updated_at: string;
};

export type EventPayload = {
  title: string;
  description?: string;
  event_kind: EventKind;
  local_at: string;
  timezone_id: string;
  notification_minutes_before: number | null;
};

export const eventKindOptions: Array<{ value: EventKind; label: string }> = [
  { value: "general", label: "予定" },
  { value: "meeting", label: "会議" },
  { value: "appointment", label: "約束" },
  { value: "reminder", label: "リマインド" },
  { value: "deadline", label: "締切" },
  { value: "anniversary", label: "記念日" },
  { value: "travel", label: "旅行" },
];

export function formatEventKindLabel(eventKind: EventKind) {
  return eventKindOptions.find((option) => option.value === eventKind)?.label ?? eventKind;
}

export function formatEventActionStateLabel(actionState: EventActionState) {
  switch (actionState) {
    case "pending":
      return "未対応";
    case "completed":
      return "完了";
  }
}

export async function eventPageLoader({
  params,
  request,
}: LoaderFunctionArgs): Promise<EventRecord | null> {
  if (!params.eventId) {
    return null;
  }

  return requestJson<EventRecord>(`/events/${params.eventId}`, {
    signal: request.signal,
  });
}

export async function saveEvent(eventId: string | null, payload: EventPayload) {
  return requestJson<EventRecord>(eventId ? `/events/${eventId}` : "/events", {
    method: eventId ? "PATCH" : "POST",
    body: JSON.stringify(payload),
  });
}

export async function deleteEvent(eventId: string) {
  return requestJson<{ ok: boolean }>(`/events/${eventId}`, {
    method: "DELETE",
  });
}

export async function updateEventActionState(eventId: string, actionState: EventActionState) {
  return requestJson<EventRecord>(`/events/${eventId}/action-state`, {
    method: "PATCH",
    body: JSON.stringify({ action_state: actionState }),
  });
}
