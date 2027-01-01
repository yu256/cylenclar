import { startTransition, useDeferredValue, useState } from "react";
import { Link, useLoaderData, useLocation, useNavigate } from "react-router";
import { CalendarClock } from "lucide-react";

import type { UpcomingItem, UpcomingPageData } from "../api/upcoming-api";
import {
  buildOccurrenceDisplayGroups,
  money,
  formatOccurrenceDisplayGroupLabel,
  resolveOccurrenceDisplayGroupLink,
} from "@/features/contracts";
import {
  formatDayLabel,
  formatDualTimezoneLabel,
  formatRelativeDayLabel,
  utcToDateKeyInTimezone,
} from "@/shared/lib/datetime";
import { detectUserTimezone } from "@/shared/lib/timezone";
import { normalizeSearchText } from "@/shared/lib/utils";
import { Badge } from "@/shared/ui/badge";
import { Button } from "@/shared/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/shared/ui/card";
import { Tabs, TabsList, TabsTrigger } from "@/shared/ui/tabs";

type UpcomingDisplayItem = {
  id: string;
  source_type: UpcomingItem["source_type"];
  visual_kind: UpcomingItem["visual_kind"] | "billing_renewal";
  timezone_id: string;
  time: UpcomingPageData["items"][number]["time"];
  action_label: string;
  deep_link: string;
  display_title: string;
};

function toneForUpcoming(visualKind: UpcomingDisplayItem["visual_kind"]) {
  switch (visualKind) {
    case "cancellation":
    case "deadline":
      return "destructive" as const;
    case "billing":
      return "outline" as const;
    case "billing_renewal":
      return "secondary" as const;
    case "ordinary_event":
      return "default" as const;
    case "renewal":
    case "contract_milestone":
      return "secondary" as const;
  }
}

function buildUpcomingDisplayItems(items: UpcomingItem[]) {
  return buildOccurrenceDisplayGroups(items, {
    getId: (item) => `${item.source_type}:${item.source_id}`,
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
      id: group.id,
      source_type: item.source_type,
      visual_kind: group.kind === "billing_renewal" ? "billing_renewal" : item.visual_kind,
      timezone_id: item.timezone_id,
      time: item.time,
      action_label:
        item.action_state === "completed"
          ? "対応済み"
          : item.action_state === "pending"
            ? "未対応"
            : "",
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
    } satisfies UpcomingDisplayItem;
  });
}

function groupByDate(items: UpcomingDisplayItem[], viewerTz: string) {
  return items.reduce<Map<string, UpcomingDisplayItem[]>>((map, item) => {
    const key =
      item.time.kind === "date"
        ? item.time.date
        : utcToDateKeyInTimezone(item.time.utc_at, viewerTz);
    map.set(key, [...(map.get(key) ?? []), item]);
    return map;
  }, new Map<string, UpcomingDisplayItem[]>());
}

export function UpcomingPage() {
  const { issues, items, days } = useLoaderData<UpcomingPageData>();
  const navigate = useNavigate();
  const location = useLocation();
  const [searchText, setSearchText] = useState("");
  const deferredSearchText = useDeferredValue(searchText);

  const viewerTz = detectUserTimezone();
  const displayItems = buildUpcomingDisplayItems(items);

  const filteredItems = displayItems.filter((item) => {
    const query = normalizeSearchText(deferredSearchText);
    return query ? normalizeSearchText(item.display_title).includes(query) : true;
  });

  const grouped = [...groupByDate(filteredItems, viewerTz).entries()].sort(([a], [b]) =>
    a.localeCompare(b),
  );
  const directCount = filteredItems.filter((item) => item.source_type === "ordinary_event").length;
  const contractCount = filteredItems.length - directCount;

  return (
    <div className="space-y-6">
      {issues.length > 0 && (
        <p role="alert">契約を{issues.length}件読み込めません。表示は読み込めた分です。</p>
      )}
      <Card className="app-panel">
        <CardHeader className="px-6 py-5">
          <div className="flex flex-col gap-4 lg:flex-row lg:items-center lg:justify-between">
            <div className="flex flex-wrap items-center gap-3">
              <CardTitle className="text-2xl">近日予定</CardTitle>
              <div className="flex flex-wrap gap-2">
                <Badge>全 {filteredItems.length}</Badge>
                <Badge variant="secondary">予定 {directCount}</Badge>
                <Badge variant="outline">契約 {contractCount}</Badge>
              </div>
            </div>
            <div className="flex flex-wrap items-center gap-3">
              <input
                value={searchText}
                onChange={(event) => setSearchText(event.target.value)}
                placeholder="タイトルで検索"
                className="h-10 rounded-full border border-border/70 bg-white/80 px-4 text-sm outline-none ring-0 lg:w-56"
              />
              <Tabs value={String(days)}>
                <TabsList>
                  {[7, 30, 90].map((windowDays) => (
                    <TabsTrigger
                      key={windowDays}
                      value={String(windowDays)}
                      onClick={() => {
                        const params = new URLSearchParams(location.search);
                        params.set("days", String(windowDays));
                        startTransition(() => {
                          void navigate(
                            {
                              pathname: location.pathname,
                              search: `?${params.toString()}`,
                            },
                            { viewTransition: true },
                          );
                        });
                      }}
                    >
                      {windowDays}日
                    </TabsTrigger>
                  ))}
                </TabsList>
              </Tabs>
            </div>
          </div>
        </CardHeader>
      </Card>

      {grouped.length === 0 ? (
        <Card className="app-panel">
          <CardContent className="px-6 py-6 text-sm text-muted-foreground">
            {issues.length ? "読み込めた範囲に予定はありません。" : "この期間に予定はありません。"}
          </CardContent>
        </Card>
      ) : (
        <div className="space-y-4">
          {grouped.map(([dateKey, dayItems]) => (
            <Card key={dateKey} className="app-panel overflow-hidden">
              <CardHeader className="flex flex-col gap-3 px-6 py-5 md:flex-row md:items-center md:justify-between">
                <div className="flex flex-wrap items-baseline gap-3">
                  <CardTitle className="text-2xl">{formatDayLabel(dateKey)}</CardTitle>
                  <span className="text-sm text-muted-foreground">
                    {formatRelativeDayLabel(dateKey)}
                  </span>
                </div>
                <Badge variant="outline">
                  <CalendarClock />
                  {dayItems.length}件
                </Badge>
              </CardHeader>
              <CardContent className="grid gap-3 px-6 pb-6">
                {dayItems.map((item) => (
                  <Link key={item.id} to={item.deep_link} viewTransition>
                    <Card className="app-panel-quiet border-transparent bg-white/72 transition hover:translate-y-[-1px] hover:bg-white">
                      <CardContent className="flex flex-col gap-4 px-5 py-5 md:flex-row md:items-start md:justify-between">
                        <div className="space-y-2">
                          <div className="flex flex-wrap items-center gap-2">
                            <Badge variant={toneForUpcoming(item.visual_kind)}>
                              {item.source_type === "ordinary_event" ? "予定" : "契約"}
                            </Badge>
                            {item.action_label && (
                              <Badge variant="outline">{item.action_label}</Badge>
                            )}
                          </div>
                          <div className="space-y-1">
                            <div className="text-sm font-semibold">{item.display_title}</div>
                            <div className="text-xs text-muted-foreground">
                              {item.time.kind === "date"
                                ? item.time.date
                                : formatDualTimezoneLabel(
                                    item.time.utc_at,
                                    item.timezone_id,
                                    viewerTz,
                                  )}
                            </div>
                          </div>
                        </div>
                        <Button variant="ghost" size="sm">
                          詳細
                        </Button>
                      </CardContent>
                    </Card>
                  </Link>
                ))}
              </CardContent>
            </Card>
          ))}
        </div>
      )}
    </div>
  );
}
