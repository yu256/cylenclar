import { startTransition } from "react";
import { Link, useLoaderData, useLocation, useNavigate } from "react-router";
import { ArrowLeft, ArrowRight, BellRing, Plus } from "lucide-react";

import type { CalendarPageData, CalendarVisualKind } from "../api/calendar-api";
import { buildCalendarDayCellModel } from "../model/calendar-day-cell";
import {
  buildOccurrenceDisplayGroups,
  money,
  formatOccurrenceDisplayGroupLabel,
  resolveOccurrenceDisplayGroupLink,
} from "@/features/contracts";
import {
  addMonths,
  buildMonthGrid,
  formatDayLabel,
  formatDualTimezoneLabel,
  formatMonthLabel,
  parseMonthKey,
  startOfCurrentMonth,
  toDateKey,
  toMonthKey,
  utcToDateKeyInTimezone,
} from "@/shared/lib/datetime";
import { getHoliday } from "@/shared/lib/holidays";
import { detectUserTimezone } from "@/shared/lib/timezone";
import { cn } from "@/shared/lib/utils";
import { Badge } from "@/shared/ui/badge";
import { Button } from "@/shared/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/shared/ui/card";
import { ScrollArea } from "@/shared/ui/scroll-area";
import { Separator } from "@/shared/ui/separator";
import { useMediaQuery } from "@/shared/lib/use-media-query";
import { Sheet, SheetContent, SheetHeader, SheetTitle } from "@/shared/ui/sheet";

const weekdayLabels = ["日", "月", "火", "水", "木", "金", "土"];

type CalendarDisplayVisualKind = CalendarVisualKind | "billing_renewal";
type CalendarDisplayItem = {
  calendar_item_id: string;
  source_type: CalendarPageData["items"][number]["source_type"];
  subtitle: string | null;
  visual_kind: CalendarDisplayVisualKind;
  action_label: string;
  timezone_id: string;
  time: CalendarPageData["items"][number]["time"];
  deep_link: string;
  display_title: string;
};

const visualMeta: Record<
  CalendarDisplayVisualKind,
  {
    label: string;
    cellClassName: string;
    badgeClassName: string;
    dotClassName: string;
  }
> = {
  ordinary_event: {
    label: "予定",
    cellClassName: "border-sky-200 bg-sky-100/70 text-sky-950",
    badgeClassName: "border-sky-200 bg-sky-100/70 text-sky-950",
    dotClassName: "bg-sky-400",
  },
  deadline: {
    label: "締切",
    cellClassName: "border-amber-200 bg-amber-100/80 text-amber-950",
    badgeClassName: "border-amber-200 bg-amber-100/80 text-amber-950",
    dotClassName: "bg-amber-400",
  },
  billing: {
    label: "請求",
    cellClassName: "border-emerald-200 bg-emerald-100/80 text-emerald-950",
    badgeClassName: "border-emerald-200 bg-emerald-100/80 text-emerald-950",
    dotClassName: "bg-emerald-400",
  },
  renewal: {
    label: "更新",
    cellClassName: "border-violet-200 bg-violet-100/80 text-violet-950",
    badgeClassName: "border-violet-200 bg-violet-100/80 text-violet-950",
    dotClassName: "bg-violet-400",
  },
  billing_renewal: {
    label: "請求・更新",
    cellClassName: "border-teal-200 bg-teal-100/80 text-teal-950",
    badgeClassName: "border-teal-200 bg-teal-100/80 text-teal-950",
    dotClassName: "bg-teal-400",
  },
  cancellation: {
    label: "解約",
    cellClassName: "border-rose-200 bg-rose-100/80 text-rose-950",
    badgeClassName: "border-rose-200 bg-rose-100/80 text-rose-950",
    dotClassName: "bg-rose-400",
  },
  contract_milestone: {
    label: "契約の節目",
    cellClassName: "border-cyan-200 bg-cyan-100/80 text-cyan-950",
    badgeClassName: "border-cyan-200 bg-cyan-100/80 text-cyan-950",
    dotClassName: "bg-cyan-400",
  },
};

function buildCalendarDisplayItems(items: CalendarPageData["items"]) {
  return buildOccurrenceDisplayGroups(items, {
    getId: (item) => item.calendar_item_id,
    getContractId: (item) => item.contract_id,
    getOccurrenceKind: (item) => item.occurrence_kind,
    getOccursAtKey: (item) => (item.time.kind === "date" ? item.time.date : item.time.utc_at),
  }).map((group) => {
    const item = group.items[0];
    const deadline = group.items.find((row) => row.renewal_deadline)?.renewal_deadline;
    const occurrenceLabel = item.occurrence_kind
      ? formatOccurrenceDisplayGroupLabel(group, (current) => current.occurrence_kind)
      : null;

    return {
      calendar_item_id: group.id,
      source_type: item.source_type,
      subtitle: item.subtitle,
      visual_kind: group.kind === "billing_renewal" ? "billing_renewal" : item.visual_kind,
      action_label:
        item.action_state === "completed"
          ? "対応済み"
          : item.action_state === "pending"
            ? "未対応"
            : "",
      timezone_id: item.timezone_id,
      time: item.time,
      deep_link: resolveOccurrenceDisplayGroupLink(group, {
        getContractId: (current) => current.contract_id,
        getDeepLink: (current) => current.deep_link,
      }),
      display_title:
        item.title +
        (occurrenceLabel
          ? "　" +
            (item.source === "settlement"
              ? "最終精算"
              : item.source === "once"
                ? "単発請求"
                : occurrenceLabel)
          : "") +
        (item.source ? "　" + money(item.price ?? null) : "") +
        (deadline
          ? "　更新の解約期限 " +
            formatDualTimezoneLabel(deadline, item.timezone_id, detectUserTimezone(), true)
          : ""),
    } satisfies CalendarDisplayItem;
  });
}

function updateSearch(
  location: ReturnType<typeof useLocation>,
  navigate: ReturnType<typeof useNavigate>,
  next: { monthKey?: string; dayKey?: string | null },
) {
  const params = new URLSearchParams(location.search);

  if (next.monthKey) {
    params.set("month", next.monthKey);
  }
  if (next.dayKey) {
    params.set("day", next.dayKey);
  } else {
    params.delete("day");
  }

  startTransition(() => {
    void navigate(
      {
        pathname: location.pathname,
        search: `?${params.toString()}`,
      },
      { viewTransition: true },
    );
  });
}

function DayDetailContent({
  selectedItems,
  viewerTz,
  dayKey,
}: {
  selectedItems: CalendarDisplayItem[];
  viewerTz: string;
  dayKey: string;
}) {
  return (
    <div className="space-y-3">
      <div className="flex gap-2">
        <Button size="sm" variant="outline" asChild>
          <Link to={`/events/new?date=${dayKey}`} viewTransition>
            <Plus />
            予定を追加
          </Link>
        </Button>
        <Button size="sm" variant="outline" asChild>
          <Link to={`/contracts/new?date=${dayKey}`} viewTransition>
            <Plus />
            契約を追加
          </Link>
        </Button>
      </div>
      {selectedItems.length === 0 ? (
        <Card className="app-panel-quiet border-dashed shadow-none">
          <CardContent className="px-5 py-5 text-sm text-muted-foreground">
            この日に表示できる予定はありません。
          </CardContent>
        </Card>
      ) : (
        selectedItems.map((item) => (
          <Link key={item.calendar_item_id} to={item.deep_link} viewTransition className="block">
            <Card className="app-panel-quiet border-transparent bg-white/72 transition hover:-translate-y-px hover:bg-white">
              <CardContent className="space-y-3 px-5 py-5">
                <div className="flex flex-wrap items-center gap-2">
                  <Badge className={visualMeta[item.visual_kind].badgeClassName}>
                    {visualMeta[item.visual_kind].label}
                  </Badge>
                  {item.action_label && <Badge variant="outline">{item.action_label}</Badge>}
                </div>
                <div className="space-y-1">
                  <div className="text-sm font-semibold">{item.display_title}</div>
                  <div className="text-xs text-muted-foreground">
                    {item.time.kind === "date"
                      ? item.time.date
                      : formatDualTimezoneLabel(item.time.utc_at, item.timezone_id, viewerTz)}
                  </div>
                </div>
                {item.subtitle ? (
                  <p className="text-sm leading-6 text-muted-foreground">{item.subtitle}</p>
                ) : null}
              </CardContent>
            </Card>
          </Link>
        ))
      )}
    </div>
  );
}

export function CalendarPage() {
  const { issues, items, monthKey, selectedDayKey } = useLoaderData<CalendarPageData>();
  const navigate = useNavigate();
  const location = useLocation();

  const displayItems = buildCalendarDisplayItems(items);
  const month = parseMonthKey(monthKey) ?? startOfCurrentMonth();
  const weeks = buildMonthGrid(month);
  const todayKey = toDateKey(new Date());
  const fallbackDayKey = todayKey.startsWith(monthKey) ? todayKey : `${monthKey}-01`;
  const activeDayKey = selectedDayKey ?? fallbackDayKey;
  const viewerTz = detectUserTimezone();

  const isDesktop = useMediaQuery("(min-width: 72rem)");

  const itemsByDate = new Map<string, CalendarDisplayItem[]>();
  for (const item of displayItems) {
    const dateKey =
      item.time.kind === "date"
        ? item.time.date
        : utcToDateKeyInTimezone(item.time.utc_at, viewerTz);
    itemsByDate.set(dateKey, [...(itemsByDate.get(dateKey) ?? []), item]);
  }

  const selectedItems = itemsByDate.get(activeDayKey) ?? [];
  const directEventCount = displayItems.filter(
    (item) => item.source_type === "ordinary_event",
  ).length;
  const milestoneCount = displayItems.length - directEventCount;
  const riskCount = displayItems.filter(
    (item) => item.visual_kind === "deadline" || item.visual_kind === "cancellation",
  ).length;

  return (
    <div className="@container/calendar-page">
      {issues.length > 0 && (
        <p role="alert">契約を{issues.length}件読み込めません。表示は読み込めた分です。</p>
      )}
      <div className="grid gap-6 @6xl/calendar-page:grid-cols-[minmax(0,1fr)_23rem]">
        <div className="min-w-0 space-y-6">
          <Card className="app-panel overflow-hidden">
            <CardHeader className="px-4 py-4 sm:px-6 sm:py-5">
              <div className="flex flex-col gap-4 @md/card-header:flex-row @md/card-header:items-center @md/card-header:justify-between">
                <div className="flex flex-wrap items-center gap-3">
                  <CardTitle className="text-2xl @md/card-header:text-3xl">
                    {formatMonthLabel(month)}
                  </CardTitle>
                  <div className="flex flex-wrap gap-2">
                    <Badge>予定 {directEventCount}</Badge>
                    <Badge variant="secondary">契約 {milestoneCount}</Badge>
                    {riskCount > 0 ? <Badge variant="destructive">要確認 {riskCount}</Badge> : null}
                  </div>
                </div>
                <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
                  <div className="flex gap-2">
                    <Button
                      size="sm"
                      variant="outline"
                      onClick={() =>
                        updateSearch(location, navigate, {
                          monthKey: toMonthKey(addMonths(month, -1)),
                          dayKey: null,
                        })
                      }
                    >
                      <ArrowLeft />
                      <span className="hidden @sm/card-header:inline">前の月</span>
                    </Button>
                    <Button
                      size="sm"
                      variant="outline"
                      onClick={() =>
                        updateSearch(location, navigate, {
                          monthKey: toMonthKey(startOfCurrentMonth()),
                          dayKey: toDateKey(new Date()),
                        })
                      }
                    >
                      今日
                    </Button>
                    <Button
                      size="sm"
                      variant="outline"
                      onClick={() =>
                        updateSearch(location, navigate, {
                          monthKey: toMonthKey(addMonths(month, 1)),
                          dayKey: null,
                        })
                      }
                    >
                      <span className="hidden @sm/card-header:inline">次の月</span>
                      <ArrowRight />
                    </Button>
                  </div>
                  <div className="flex gap-2">
                    <Button size="sm" variant="outline" asChild>
                      <Link to={`/events/new?date=${activeDayKey}`} viewTransition>
                        <Plus />
                        予定
                      </Link>
                    </Button>
                    <Button size="sm" variant="outline" asChild>
                      <Link to={`/contracts/new?date=${activeDayKey}`} viewTransition>
                        <Plus />
                        契約
                      </Link>
                    </Button>
                  </div>
                </div>
              </div>
            </CardHeader>
            <CardContent className="px-0 pb-0">
              <div className="@container/calendar-grid overflow-x-auto">
                <div className="min-w-[21rem]">
                  <div className="grid grid-cols-7 border-y border-border/70 bg-background/60">
                    {weekdayLabels.map((label, i) => (
                      <div
                        key={label}
                        className={cn(
                          "px-1 py-2 text-center text-[0.65rem] font-semibold uppercase tracking-[0.16em] @xl/calendar-grid:px-3 @xl/calendar-grid:py-3 @xl/calendar-grid:text-[0.72rem] @xl/calendar-grid:tracking-[0.22em]",
                          i === 0
                            ? "text-red-500"
                            : i === 6
                              ? "text-blue-500"
                              : "text-muted-foreground",
                        )}
                      >
                        {label}
                      </div>
                    ))}
                  </div>
                  <div className="grid grid-cols-7">
                    {weeks.flat().map((day) => {
                      const dateKey = toDateKey(day);
                      const dayItems = itemsByDate.get(dateKey) ?? [];
                      const dayCellModel = buildCalendarDayCellModel(dayItems);
                      const isCurrentMonth = day.getMonth() === month.getMonth();
                      const isSelected = dateKey === activeDayKey;
                      const isToday = dateKey === todayKey;
                      const holiday = getHoliday(dateKey, viewerTz);
                      const dow = day.getDay();
                      const isSunday = dow === 0;
                      const isSaturday = dow === 6;

                      return (
                        <button
                          key={dateKey}
                          type="button"
                          onClick={() => updateSearch(location, navigate, { dayKey: dateKey })}
                          className={cn(
                            "min-h-20 border-b border-r border-border/60 px-1.5 py-2 text-left transition-colors @xl/calendar-grid:min-h-28 @xl/calendar-grid:px-2.5 @xl/calendar-grid:py-2.5 @4xl/calendar-grid:min-h-36 @4xl/calendar-grid:px-3 @4xl/calendar-grid:py-3",
                            isSelected ? "bg-primary/8" : "bg-background/45 hover:bg-background/75",
                          )}
                        >
                          <div className="mb-2 flex items-center justify-between @xl/calendar-grid:mb-3">
                            <span
                              className={cn(
                                "inline-flex size-7 items-center justify-center rounded-full text-xs font-semibold @xl/calendar-grid:size-8 @xl/calendar-grid:text-sm",
                                isToday && "bg-primary text-primary-foreground",
                                !isToday &&
                                  isCurrentMonth &&
                                  (holiday || isSunday
                                    ? "text-red-500"
                                    : isSaturday
                                      ? "text-blue-500"
                                      : "text-foreground"),
                                !isCurrentMonth && "text-muted-foreground/55",
                              )}
                            >
                              {day.getDate()}
                            </span>
                            {dayItems.length > 0 ? (
                              <span className="text-[0.65rem] font-medium text-muted-foreground @xl/calendar-grid:text-[0.72rem]">
                                {dayItems.length}
                              </span>
                            ) : null}
                          </div>
                          {holiday ? (
                            <div className="mb-1.5 hidden truncate text-[0.65rem] font-medium leading-tight text-red-400 @xl/calendar-grid:block">
                              {holiday}
                            </div>
                          ) : null}

                          <div className="@xl/calendar-grid:hidden">
                            {dayCellModel.compactItems.length > 0 ? (
                              <div className="space-y-1">
                                {dayCellModel.compactItems.map((item) => (
                                  <div
                                    key={item.calendar_item_id}
                                    className={cn(
                                      "truncate rounded border px-1 py-0.5 text-[0.6rem] font-medium leading-tight",
                                      visualMeta[item.visual_kind].cellClassName,
                                    )}
                                  >
                                    {item.display_title}
                                  </div>
                                ))}
                                {dayCellModel.compactOverflowCount > 0 ? (
                                  <div className="px-0.5 text-[0.6rem] font-medium text-muted-foreground">
                                    +{dayCellModel.compactOverflowCount}
                                  </div>
                                ) : null}
                              </div>
                            ) : null}
                          </div>

                          <div className="hidden space-y-1.5 @xl/calendar-grid:block @4xl/calendar-grid:hidden">
                            {dayCellModel.comfortableItems.map((item) => (
                              <div
                                key={item.calendar_item_id}
                                className={cn(
                                  "rounded-2xl border px-2 py-1.5 text-[0.68rem] font-medium leading-4",
                                  visualMeta[item.visual_kind].cellClassName,
                                )}
                              >
                                <span className="line-clamp-2">{item.display_title}</span>
                              </div>
                            ))}
                            {dayCellModel.comfortableOverflowCount > 0 ? (
                              <div className="px-1 text-[0.72rem] font-medium text-muted-foreground">
                                ほか {dayCellModel.comfortableOverflowCount} 件
                              </div>
                            ) : null}
                          </div>

                          <div className="hidden space-y-1.5 @4xl/calendar-grid:block">
                            {dayCellModel.expandedItems.map((item) => (
                              <div
                                key={item.calendar_item_id}
                                className={cn(
                                  "rounded-2xl border px-2.5 py-1.5 text-[0.72rem] font-medium leading-4",
                                  visualMeta[item.visual_kind].cellClassName,
                                )}
                              >
                                <span className="line-clamp-2">{item.display_title}</span>
                              </div>
                            ))}
                            {dayCellModel.expandedOverflowCount > 0 ? (
                              <div className="px-1 text-[0.72rem] font-medium text-muted-foreground">
                                ほか {dayCellModel.expandedOverflowCount} 件
                              </div>
                            ) : null}
                          </div>
                        </button>
                      );
                    })}
                  </div>
                </div>
              </div>
            </CardContent>
          </Card>
        </div>

        <Sheet
          open={!isDesktop && selectedDayKey !== null}
          onOpenChange={(open) => {
            if (!open) updateSearch(location, navigate, { dayKey: null });
          }}
        >
          <SheetContent side="bottom" className="max-h-[85dvh] rounded-t-[28px]">
            <SheetHeader className="pb-0">
              <SheetTitle className="text-2xl">{formatDayLabel(new Date(activeDayKey))}</SheetTitle>
              {(() => {
                const h = getHoliday(activeDayKey, viewerTz);
                return h ? <p className="text-sm font-medium text-red-500">{h}</p> : null;
              })()}
            </SheetHeader>
            <ScrollArea className="flex-1 overflow-y-auto px-6 pb-[env(safe-area-inset-bottom,1rem)]">
              <DayDetailContent
                selectedItems={selectedItems}
                viewerTz={viewerTz}
                dayKey={activeDayKey}
              />
            </ScrollArea>
          </SheetContent>
        </Sheet>

        <div className="hidden space-y-6 @6xl/calendar-page:sticky @6xl/calendar-page:top-6 @6xl/calendar-page:block @6xl/calendar-page:h-fit">
          <Card className="app-panel">
            <CardHeader className="px-6 py-5">
              <CardTitle className="text-2xl">{formatDayLabel(new Date(activeDayKey))}</CardTitle>
              {(() => {
                const h = getHoliday(activeDayKey, viewerTz);
                return h ? <p className="mt-1 text-sm font-medium text-red-500">{h}</p> : null;
              })()}
            </CardHeader>
            <CardContent className="px-0 pb-0">
              <ScrollArea className="px-6 pb-6 @6xl/calendar-page:max-h-112">
                <DayDetailContent
                  selectedItems={selectedItems}
                  viewerTz={viewerTz}
                  dayKey={activeDayKey}
                />
              </ScrollArea>
            </CardContent>
          </Card>

          <Card className="app-panel">
            <CardHeader className="px-6 py-5">
              <div className="flex items-center justify-between gap-3">
                <CardTitle className="text-xl">凡例</CardTitle>
                <BellRing className="size-5 text-primary" />
              </div>
            </CardHeader>
            <CardContent className="space-y-3 px-6 pb-6">
              {Object.values(visualMeta).map((meta) => (
                <div key={meta.label} className="flex items-center justify-between gap-3">
                  <div className="flex items-center gap-3">
                    <span className={cn("size-3 rounded-full", meta.dotClassName)} />
                    <span className="text-sm font-medium">{meta.label}</span>
                  </div>
                  <Badge className={meta.badgeClassName}>{meta.label}</Badge>
                </div>
              ))}
              <div className="flex items-center justify-between gap-3">
                <div className="flex items-center gap-3">
                  <span className="size-3 rounded-full bg-red-400" />
                  <span className="text-sm font-medium">祝日</span>
                </div>
                <Badge className="border-red-200 bg-red-100/70 text-red-700">祝日</Badge>
              </div>
              <Separator />
            </CardContent>
          </Card>
        </div>
      </div>
    </div>
  );
}
