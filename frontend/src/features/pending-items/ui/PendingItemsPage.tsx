import { startTransition, useDeferredValue, useEffect, useState } from "react";
import { Link, useLoaderData, useLocation, useNavigate, useRevalidator } from "react-router";
import { AlertTriangle, CheckCheck, ListChecks } from "lucide-react";

import {
  batchUpdateActionStates,
  type PendingItem,
  type PendingItemsPageData,
} from "../api/pending-items-api";
import {
  actionableItems,
  buildBatchActionStateInput,
  isBatchCompletable,
} from "../model/pending-item-actions";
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
import { Alert, AlertDescription, AlertTitle } from "@/shared/ui/alert";
import { Badge } from "@/shared/ui/badge";
import { Button } from "@/shared/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/shared/ui/card";
import { Tabs, TabsList, TabsTrigger } from "@/shared/ui/tabs";

type PendingDisplayItem = {
  id: string;
  source_type: PendingItem["source_type"];
  visual_kind: PendingItem["visual_kind"] | "billing_renewal";
  timezone_id: string;
  time: PendingItemsPageData["items"][number]["time"];
  action_label: string;
  deep_link: string;
  display_title: string;
  is_overdue: boolean;
  items: PendingItem[];
};

function toneForPending(visualKind: PendingDisplayItem["visual_kind"], isOverdue: boolean) {
  if (isOverdue) return "destructive" as const;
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

function buildPendingDisplayItems(items: PendingItem[]): PendingDisplayItem[] {
  return buildOccurrenceDisplayGroups(items, {
    getId: (item) => `${item.source_type}:${item.source_id}`,
    getContractId: (item) => item.contract_id,
    getOccurrenceKind: (item) => item.occurrence_kind,
    getOccursAtKey: (item) => (item.time.kind === "date" ? item.time.date : item.time.utc_at),
  }).map((group) => {
    const item = group.items[0];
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
        (item.source ? "　" + money(item.price ?? null) : ""),
      is_overdue: item.is_overdue,
      items: group.items,
    };
  });
}

function groupByDate(items: PendingDisplayItem[], viewerTz: string) {
  return items.reduce<Map<string, PendingDisplayItem[]>>((map, item) => {
    const key =
      item.time.kind === "date"
        ? item.time.date
        : utcToDateKeyInTimezone(item.time.utc_at, viewerTz);
    map.set(key, [...(map.get(key) ?? []), item]);
    return map;
  }, new Map<string, PendingDisplayItem[]>());
}

export function PendingItemsPage() {
  const { issues, items, days, status } = useLoaderData<PendingItemsPageData>();
  const navigate = useNavigate();
  const location = useLocation();
  const revalidator = useRevalidator();
  const [searchText, setSearchText] = useState("");
  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const [isSubmitting, setIsSubmitting] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const deferredSearchText = useDeferredValue(searchText);

  const viewerTz = detectUserTimezone();
  const displayItems = buildPendingDisplayItems(items);
  const selectedIdSet = new Set(selectedIds);
  const isBusy = isSubmitting || revalidator.state !== "idle";

  const filteredItems = displayItems.filter((item) => {
    const query = normalizeSearchText(deferredSearchText);
    return query ? normalizeSearchText(item.display_title).includes(query) : true;
  });

  useEffect(() => {
    const selectableIds = new Set(
      buildPendingDisplayItems(items)
        .filter(isBatchCompletable)
        .map((item) => item.id),
    );
    setSelectedIds((current) => current.filter((id) => selectableIds.has(id)));
  }, [items]);

  const grouped = [...groupByDate(filteredItems, viewerTz).entries()].sort(([a], [b]) =>
    a.localeCompare(b),
  );
  const overdueCount = filteredItems.filter((item) => item.is_overdue).length;
  const pendingCount = filteredItems.length;
  const selectedItems = displayItems.filter((item) => selectedIdSet.has(item.id));
  const selectedActionCount = selectedItems.reduce(
    (count, item) => count + actionableItems(item).length,
    0,
  );
  const actionableVisibleItems = filteredItems.filter(isBatchCompletable);
  const allVisibleSelected =
    actionableVisibleItems.length > 0 &&
    actionableVisibleItems.every((item) => selectedIdSet.has(item.id));

  function navigateWithParam(key: string, value: string) {
    const params = new URLSearchParams(location.search);
    params.set(key, value);
    startTransition(() => {
      void navigate(
        { pathname: location.pathname, search: `?${params.toString()}` },
        { viewTransition: true },
      );
    });
  }

  function toggleSelection(id: string) {
    setSelectedIds((current) =>
      current.includes(id) ? current.filter((value) => value !== id) : [...current, id],
    );
  }

  function toggleVisibleSelection() {
    setSelectedIds((current) => {
      const next = new Set(current);

      if (allVisibleSelected) {
        actionableVisibleItems.forEach((item) => next.delete(item.id));
      } else {
        actionableVisibleItems.forEach((item) => next.add(item.id));
      }

      return [...next];
    });
  }

  async function handleBatchComplete() {
    setError(null);
    setMessage(null);
    setIsSubmitting(true);

    try {
      const input = buildBatchActionStateInput(selectedItems);
      if (input.events.length === 0) {
        setMessage("更新対象の未対応アイテムはありません。");
        return;
      }

      const results = await batchUpdateActionStates(input);
      const succeeded = results.filter((result) => result.ok).length;
      const failed = results.filter((result) => !result.ok);

      if (succeeded > 0) {
        setMessage(`${succeeded}件を更新しました。`);
      }
      if (failed.length > 0) {
        const detail = failed[0].error ? ` ${failed[0].error}` : "";
        setError(`一部の項目を更新できませんでした。${detail}`);
      }

      setSelectedIds([]);
      void revalidator.revalidate();
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : "項目を更新できませんでした。");
    } finally {
      setIsSubmitting(false);
    }
  }

  return (
    <div className="space-y-6">
      {issues.length > 0 && (
        <p role="alert">契約を{issues.length}件読み込めません。表示は読み込めた分です。</p>
      )}
      <Card className="app-panel">
        <CardHeader className="px-6 py-5">
          <div className="flex flex-col gap-4 lg:flex-row lg:items-center lg:justify-between">
            <div className="flex flex-wrap items-center gap-3">
              <CardTitle className="text-2xl">やること</CardTitle>
              <div className="flex flex-wrap gap-2">
                <Badge>全 {pendingCount}</Badge>
                {overdueCount > 0 ? (
                  <Badge variant="destructive">
                    <AlertTriangle className="size-3" />
                    期限切れ {overdueCount}
                  </Badge>
                ) : null}
              </div>
            </div>
            <div className="flex flex-wrap items-center gap-3">
              <input
                value={searchText}
                onChange={(event) => setSearchText(event.target.value)}
                placeholder="タイトルで検索"
                className="h-10 rounded-full border border-border/70 bg-white/80 px-4 text-sm outline-none ring-0 lg:w-56"
              />
              <Tabs value={status}>
                <TabsList>
                  <TabsTrigger
                    value="pending"
                    onClick={() => navigateWithParam("status", "pending")}
                  >
                    未対応のみ
                  </TabsTrigger>
                  <TabsTrigger value="all" onClick={() => navigateWithParam("status", "all")}>
                    全て
                  </TabsTrigger>
                </TabsList>
              </Tabs>
              <Tabs value={days}>
                <TabsList>
                  {(["7", "30", "all"] as const).map((windowDays) => (
                    <TabsTrigger
                      key={windowDays}
                      value={windowDays}
                      onClick={() => navigateWithParam("days", windowDays)}
                    >
                      {windowDays === "all" ? "全て" : `${windowDays}日`}
                    </TabsTrigger>
                  ))}
                </TabsList>
              </Tabs>
              <Button
                variant="outline"
                onClick={toggleVisibleSelection}
                disabled={isBusy || actionableVisibleItems.length === 0}
              >
                {allVisibleSelected ? "選択解除" : "表示中を選択"}
              </Button>
              <Button
                onClick={() => void handleBatchComplete()}
                disabled={isBusy || selectedActionCount === 0}
              >
                <CheckCheck className="size-4" />
                選択した{selectedActionCount}件を完了
              </Button>
            </div>
          </div>
        </CardHeader>
      </Card>

      {error ? (
        <Alert
          variant="destructive"
          className="app-panel border-destructive/20 bg-destructive/5 px-5 py-4"
        >
          <AlertTitle>更新に失敗しました</AlertTitle>
          <AlertDescription>{error}</AlertDescription>
        </Alert>
      ) : null}
      {message ? (
        <Alert className="app-panel border-emerald-200 bg-emerald-50/80 px-5 py-4">
          <AlertTitle>更新しました</AlertTitle>
          <AlertDescription>{message}</AlertDescription>
        </Alert>
      ) : null}

      {grouped.length === 0 ? (
        <Card className="app-panel">
          <CardContent className="px-6 py-6 text-sm text-muted-foreground">
            {issues.length
              ? "読み込めた範囲に未対応の予定はありません。"
              : "対応が必要な予定はありません。"}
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
                  <ListChecks className="size-3.5" />
                  {dayItems.length}件
                </Badge>
              </CardHeader>
              <CardContent className="grid gap-3 px-6 pb-6">
                {dayItems.map((item) => (
                  <Card
                    key={item.id}
                    className={[
                      "app-panel-quiet border-transparent transition",
                      item.is_overdue ? "bg-destructive/5" : "bg-white/72",
                    ].join(" ")}
                  >
                    <CardContent className="flex flex-col gap-4 px-5 py-5 md:flex-row md:items-start md:justify-between">
                      <div className="flex items-start gap-4">
                        {item.source_type === "ordinary_event" && (
                          <input
                            type="checkbox"
                            checked={selectedIdSet.has(item.id)}
                            onChange={() => toggleSelection(item.id)}
                            disabled={!isBatchCompletable(item) || isBusy}
                            aria-label={`${item.display_title}を選択`}
                            className="mt-1 size-4 rounded border-border/70 accent-primary"
                          />
                        )}
                        <div className="space-y-2">
                          <div className="flex flex-wrap items-center gap-2">
                            <Badge variant={toneForPending(item.visual_kind, item.is_overdue)}>
                              {item.source_type === "ordinary_event" ? "予定" : "契約"}
                            </Badge>
                            {item.action_label && (
                              <Badge variant="outline">{item.action_label}</Badge>
                            )}
                            {item.is_overdue ? (
                              <Badge variant="destructive">
                                <AlertTriangle className="size-3" />
                                期限切れ
                              </Badge>
                            ) : null}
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
                      </div>
                      <Button asChild variant="ghost" size="sm">
                        <Link to={item.deep_link} viewTransition>
                          詳細
                        </Link>
                      </Button>
                    </CardContent>
                  </Card>
                ))}
              </CardContent>
            </Card>
          ))}
        </div>
      )}
    </div>
  );
}
