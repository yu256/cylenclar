export {
  deleteEvent,
  eventKindOptions,
  formatEventActionStateLabel,
  formatEventKindLabel,
  formatNotificationMinutesLabel,
  eventPageLoader,
  isPresetValue,
  notificationMinutesPresets,
  saveEvent,
  type EventActionState,
  type EventKind,
  type EventPayload,
  type EventRecord,
  updateEventActionState,
} from "./api/events-api";

export async function loadEventFormPage() {
  const { EventFormPage } = await import("./ui/EventFormPage");
  return { Component: EventFormPage };
}
