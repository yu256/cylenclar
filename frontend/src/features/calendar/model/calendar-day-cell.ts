type CalendarDayCellItem<TVisualKind extends string = string> = {
  calendar_item_id: string;
  visual_kind: TVisualKind;
};

export type CalendarDayCellModel<TItem extends CalendarDayCellItem> = {
  compactItems: TItem[];
  compactOverflowCount: number;
  comfortableItems: TItem[];
  comfortableOverflowCount: number;
  expandedItems: TItem[];
  expandedOverflowCount: number;
};

export function buildCalendarDayCellModel<TItem extends CalendarDayCellItem>(
  items: TItem[],
): CalendarDayCellModel<TItem> {
  const compactItems = items.slice(0, 2);
  const comfortableItems = items.slice(0, 1);
  const expandedItems = items.slice(0, 3);

  return {
    compactItems,
    compactOverflowCount: Math.max(items.length - compactItems.length, 0),
    comfortableItems,
    comfortableOverflowCount: Math.max(items.length - comfortableItems.length, 0),
    expandedItems,
    expandedOverflowCount: Math.max(items.length - expandedItems.length, 0),
  };
}
