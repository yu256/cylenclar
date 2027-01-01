import { useEffect } from "react";
import { useRevalidator } from "react-router";
import { money, type Charge, type Detail, type Summary } from "../api/contracts-api";
import { formatDualTimezoneLabel, utcToDateKeyInTimezone } from "@/shared/lib/datetime";
import { detectUserTimezone } from "@/shared/lib/timezone";
import { Badge } from "@/shared/ui/badge";
import { Button } from "@/shared/ui/button";

export function useRefresh(summaries: Summary[], enabled = true) {
  const { revalidate } = useRevalidator();
  const next = Math.min(
    ...summaries.flatMap((s) =>
      [
        s.next_deadline,
        s.renewal_deadline,
        s.next_charge.kind === "scheduled" ? s.next_charge.related_deadline?.at : null,
      ].flatMap((d) => (d && Date.parse(d) > Date.now() ? [Date.parse(d)] : [])),
    ),
  );
  const zones = [...new Set(summaries.map((s) => s.zone))].join(",");
  useEffect(() => {
    if (!enabled) return;
    let time = Date.now();
    const refresh = () => {
      if (!document.hidden) void revalidate();
    };
    const timer = setInterval(
      () => {
        const now = Date.now();
        if (
          (time < next && now >= next) ||
          zones
            .split(",")
            .some(
              (z) =>
                z &&
                utcToDateKeyInTimezone(new Date(time).toISOString(), z) !==
                  utcToDateKeyInTimezone(new Date(now).toISOString(), z),
            )
        )
          refresh();
        time = now;
      },
      Math.min(30000, Math.max(1000, next - Date.now())),
    );
    document.addEventListener("visibilitychange", refresh);
    return () => {
      clearInterval(timer);
      document.removeEventListener("visibilitychange", refresh);
    };
  }, [zones, next, enabled, revalidate]);
}
export const sourceLabel = {
  first: "初回請求",
  recurring: "定期請求",
  once: "単発請求",
  settlement: "最終精算",
};
export function nextText(s: Summary) {
  const c = s.next_charge;
  if (c.kind === "scheduled")
    return (c.on === s.local_today ? "今日" : c.on) + "　" + money(c.price);
  return {
    paused: "休止中",
    unconfirmed: "通常請求は未確認",
    none: "今後の請求なし",
    unspecified: "請求日未設定",
  }[c.kind];
}
export function Forecast({
  s,
  detail,
  change,
  preview = false,
}: {
  s: Summary;
  detail?: Detail;
  preview?: boolean;
  change?: (c: Charge) => void;
}) {
  const c = s.next_charge;
  const related = c.kind === "scheduled" ? c.related_deadline : null;
  const deadlineDay = (at: string) =>
    utcToDateKeyInTimezone(
      s.day_ends.includes(at) ? new Date(Date.parse(at) - 1).toISOString() : at,
      s.zone,
    );
  const format = (at: string) => {
    const viewer = detectUserTimezone();
    const exact = formatDualTimezoneLabel(at, s.zone, viewer, true);
    if (!s.day_ends.includes(at)) return exact;
    const last = deadlineDay(at);
    return last + "まで" + (viewer === s.zone ? "" : "（" + exact + "）");
  };
  const expired = (at: string) => Date.parse(at) <= Date.parse(s.as_of);
  const planned = s.cancel_on;
  const near =
    related &&
    (detail || s.cancel_on || Date.parse(related.at) - Date.parse(s.as_of) <= 3 * 86400000);
  const total = s.remaining;
  return (
    <section className="space-y-3 text-sm">
      <div className="flex flex-wrap items-center gap-2">
        <Badge variant="secondary">
          {{ active: "利用中", paused: "休止中", cancelled: "更新停止" }[s.state]}
        </Badge>
        {c.kind === "scheduled" && <span>{sourceLabel[c.source]}</span>}
      </div>
      <p className="text-xl font-semibold tracking-tight tabular-nums">{nextText(s)}</p>
      {c.kind === "unconfirmed" && c.settlement && (
        <p>
          最終精算　{c.settlement.on}　{money(c.settlement.price)}
        </p>
      )}
      {near && related && (
        <p className="rounded-xl bg-secondary p-3">
          {related.basis === "trial" ? "無料期間の解約期限" : "今回の解約期限"}　
          {format(related.at)}
          {expired(related.at) && "（期限経過）"}
        </p>
      )}
      {detail?.terms.trial && <p>無料期間の最終日　{detail.terms.trial.last_day}</p>}
      {planned &&
        planned >= s.local_today &&
        [related?.at, s.renewal_deadline, s.next_deadline].some(
          (at) => at && (planned > deadlineDay(at) || (expired(at) && planned === deadlineDay(at))),
        ) && <p className="text-destructive">この予定日では解約期限に間に合いません。</p>}
      {s.cancel_on && (
        <p className="font-medium">
          {s.cancel_on < s.local_today ? "解約予定を確認　" : "解約予定　"}
          {s.cancel_on}
          {s.plan_notice && (
            <span className="block text-xs">
              お知らせ　{formatDualTimezoneLabel(s.plan_notice, s.zone, detectUserTimezone(), true)}
            </span>
          )}
        </p>
      )}
      {s.next_price_change && (
        <p>
          {s.next_price_change.on}から {money(s.next_price_change.price)}
        </p>
      )}
      {s.service_end && <p>最終利用日　{s.service_end}</p>}
      {s.next_renewal && <p>次回更新　{s.next_renewal}</p>}
      {s.renewal_deadline && s.renewal_deadline !== related?.at && (
        <p>
          更新の解約期限　{format(s.renewal_deadline)}
          {expired(s.renewal_deadline) && "（期限経過）"}
        </p>
      )}
      {s.next_deadline &&
        s.next_deadline !== related?.at &&
        s.next_deadline !== s.renewal_deadline &&
        (detail || !near) && <p>次の解約期限　{format(s.next_deadline)}</p>}
      {detail && (
        <>
          {detail.charges.length > 0 && (
            <div className="divide-y rounded-xl border px-3">
              {detail.charges.map((row) => (
                <div
                  key={row.on}
                  className="flex flex-wrap items-center justify-between gap-2 py-3 tabular-nums"
                >
                  <span>
                    {row.on}　{money(row.price)}
                  </span>
                  {preview && row.notice_due && (
                    <span className="text-xs text-muted-foreground">
                      通知がオンで未送信の場合、保存後すぐに届くことがあります。
                    </span>
                  )}
                  {row.replaces_on && change ? (
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      aria-label={row.on + "からの請求を変更"}
                      onClick={() => change(row)}
                    >
                      ここから変更
                    </Button>
                  ) : (
                    <span className="text-muted-foreground">{sourceLabel[row.source]}</span>
                  )}
                </div>
              ))}
            </div>
          )}
          {detail.check_remaining_at && (
            <p>
              残る請求の確認通知　
              {formatDualTimezoneLabel(
                detail.check_remaining_at,
                s.zone,
                detectUserTimezone(),
                true,
              )}
              から
            </p>
          )}
          {detail.reference_charges.map((row) => (
            <p key={row.on} className="text-muted-foreground">
              参考　{row.on}　{money(row.price)}（集計対象外）
            </p>
          ))}
          {total.count > 0 && (
            <div className="border-t pt-3">
              <span>
                {total.regular_unknown || total.unpriced || total.subtotals.length !== 1
                  ? "判明分"
                  : "残り" + total.count + "回の予定額"}
                　{total.subtotals.map(money).join(" ＋ ")}
                {total.unpriced > 0 && "　金額未定 " + total.unpriced + "件"}
              </span>
              {c.kind === "scheduled" && c.on === s.local_today && "（本日分を含む）"}
            </div>
          )}
          {detail.removed_settlement && (
            <p role="alert">
              {detail.removed_settlement.on}の精算 {money(detail.removed_settlement.amount)}{" "}
              も削除します。
            </p>
          )}
        </>
      )}
    </section>
  );
}
