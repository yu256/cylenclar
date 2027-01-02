import { describe, expect, test } from "vitest";

import type { CalendarItem } from "../api/calendar-api";
import { buildCalendarDayCellModel } from "./calendar-day-cell";

function createCalendarItem(
  calendarItemId: string,
  visualKind: CalendarItem["visual_kind"] = "ordinary_event",
): CalendarItem {
  return {
    calendar_item_id: calendarItemId,
    source_type: "ordinary_event",
    source_id: `source-${calendarItemId}`,
    contract_id: null,
    title: `title-${calendarItemId}`,
    subtitle: null,
    occurrence_kind: null,
    visual_kind: visualKind,
    action_state: "pending",
    timezone_id: "Asia/Tokyo",
    is_overdue: false,
    time: { kind: "instant", utc_at: "2026-03-10T09:00:00Z", zone: "Asia/Tokyo" },
    deep_link: `/events/${calendarItemId}`,
  };
}

describe("buildCalendarDayCellModel", () => {
  test.each([
    {
      name: "returns empty presentation when there are no items",
      items: [],
      expected: {
        compactItemIds: [],
        compactOverflowCount: 0,
        comfortableItemIds: [],
        comfortableOverflowCount: 0,
        expandedItemIds: [],
        expandedOverflowCount: 0,
      },
    },
    {
      name: "shows the first item in all modes",
      items: [createCalendarItem("a", "billing")],
      expected: {
        compactItemIds: ["a"],
        compactOverflowCount: 0,
        comfortableItemIds: ["a"],
        comfortableOverflowCount: 0,
        expandedItemIds: ["a"],
        expandedOverflowCount: 0,
      },
    },
    {
      name: "keeps two items for compact, one for comfortable, three for expanded",
      items: [
        createCalendarItem("a", "ordinary_event"),
        createCalendarItem("b", "deadline"),
        createCalendarItem("c", "renewal"),
        createCalendarItem("d", "cancellation"),
      ],
      expected: {
        compactItemIds: ["a", "b"],
        compactOverflowCount: 2,
        comfortableItemIds: ["a"],
        comfortableOverflowCount: 3,
        expandedItemIds: ["a", "b", "c"],
        expandedOverflowCount: 1,
      },
    },
  ])("$name", ({ items, expected }) => {
    const actual = buildCalendarDayCellModel(items);

    expect({
      compactItemIds: actual.compactItems.map((item) => item.calendar_item_id),
      compactOverflowCount: actual.compactOverflowCount,
      comfortableItemIds: actual.comfortableItems.map((item) => item.calendar_item_id),
      comfortableOverflowCount: actual.comfortableOverflowCount,
      expandedItemIds: actual.expandedItems.map((item) => item.calendar_item_id),
      expandedOverflowCount: actual.expandedOverflowCount,
    }).toEqual(expected);
  });
});
