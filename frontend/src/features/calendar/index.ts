export {
  calendarPageLoader,
  type CalendarItem,
  type CalendarPageData,
  type CalendarVisualKind,
  type CalendarWindow,
} from "./api/calendar-api";

export async function loadCalendarPage() {
  const { CalendarPage } = await import("./ui/CalendarPage");
  return { Component: CalendarPage };
}
