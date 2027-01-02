import { useScheduleRefresh } from "@/shared/lib/use-schedule-refresh";
import { money, type Cadence, type Charge, type Detail, type Summary } from "../api/contracts-api";
import { deadlineDay, formatDeadline } from "../model/occurrence-display";
import { formatDualTimezoneLabel } from "@/shared/lib/datetime";
import { detectUserTimezone } from "@/shared/lib/timezone";
import { Badge } from "@/shared/ui/badge";
import { Button } from "@/shared/ui/button";

export function useRefresh(requestedAt: number | undefined, summaries: Summary[]) {
  useScheduleRefresh(
    requestedAt,
    summaries.map((s) => s.zone),
    summaries.flatMap((s) => [
      s.next_deadline,
      s.renewal_deadline,
      s.plan_deadline,
      s.plan_notice,
      s.next_charge.kind === "scheduled" ? s.next_charge.related_deadline?.show_from : null,
      s.next_charge.kind === "scheduled" ? s.next_charge.related_deadline?.at : null,
    ]),
  );
}
export function cadenceText({ kind, every }: Cadence) {
  const unit = { months: "か月", days: "日", weeks: "週", years: "年" }[kind];
  return every + unit + "ごと";
}

function changeRate({ cadence, price }: Charge & { cadence: Cadence }) {
  const interval =
    cadence.every === 1
      ? { months: "月額", years: "年額", weeks: "毎週", days: "毎日" }[cadence.kind]
      : cadenceText(cadence) + "に";
  return interval + money(price);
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
export function remainingText(s: Summary) {
  const r = s.remaining;
  if (r.regular_unknown) return "通常請求は未確認";
  if (!r.count) return "今後の請求なし";
  const amounts = r.subtotals.map(money);
  if (r.unpriced) amounts.push("金額未定 " + r.unpriced + "件");
  return "残り" + r.count + "回　" + amounts.join(" ＋ ");
}

export function changeText(old: Detail, next: Detail) {
  const rows = next.charges;
  const before = old.charges;
  const index = Array.from({ length: Math.max(rows.length, before.length) }).findIndex((_, i) => {
    const a = before[i],
      b = rows[i];
    return (
      a?.on !== b?.on ||
      a?.price?.amount !== b?.price?.amount ||
      a?.price?.currency !== b?.price?.currency
    );
  });
  if (index < 0) return "";
  const describe = (row?: Charge) => (row ? row.on + " " + money(row.price) : "予定なし");
  return describe(before[index]) + " → " + describe(rows[index]);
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
  const cancelled = s.state === "cancelled";
  const combined = c.kind === "scheduled" && s.next_renewal === c.on;
  const headline = !cancelled && c.kind === "scheduled" ? detail?.charges[0] : undefined;
  const rows = headline ? detail?.charges.slice(1) : detail?.charges;
  function rowActions(row: Charge) {
    return (
      <>
        {preview && row.notice_due && (
          <span className="text-xs text-muted-foreground">
            通知がオンで未送信の場合、保存後すぐに届くことがあります。
          </span>
        )}
        {row.replaces_on && change && (
          <Button
            type="button"
            variant="outline"
            size="sm"
            aria-label={row.on + "からの請求を変更"}
            onClick={() => change(row)}
          >
            ここから変更
          </Button>
        )}
      </>
    );
  }
  const last = s.remaining.last_regular;
  const isLastRegular = (row: Charge) => row.source === "recurring" && row.on === last?.on;
  const settlement = detail?.cancellation?.settlement;
  const showLast = last && !detail?.charges.some((row) => row.on === last.on);
  const showSettlement =
    settlement &&
    settlement.on >= s.local_today &&
    !detail?.charges.some((row) => row.source === "settlement");
  return (
    <section className={detail ? "space-y-3 text-sm" : "space-y-1 text-sm"}>
      {detail && (
        <div className="flex flex-wrap items-center gap-2">
          <Badge variant="secondary">
            {{ active: "利用中", paused: "休止中", cancelled: "更新停止" }[s.state]}
          </Badge>
          {!cancelled && c.kind === "scheduled" && (
            <span>
              {isLastRegular(c) ? "最後の通常請求" : sourceLabel[c.source]}
              {combined && "・更新"}
            </span>
          )}
        </div>
      )}
      {detail ? (
        <div className="flex flex-wrap items-center justify-between gap-2">
          <strong className="text-lg tracking-tight tabular-nums">
            {cancelled ? remainingText(s) : nextText(s)}
          </strong>
          {headline && rowActions(headline)}
        </div>
      ) : c.kind === "scheduled" ? (
        <p className="flex flex-wrap items-baseline justify-between gap-x-2 tabular-nums">
          <span>
            {c.on === s.local_today ? "今日" : c.on}　{sourceLabel[c.source]}
            {combined && "・更新"}
          </span>
          <strong className="text-base">{money(c.price)}</strong>
        </p>
      ) : (
        <p className="font-medium">{nextText(s)}</p>
      )}
      {!detail && cancelled && (
        <p className="text-muted-foreground">
          更新停止{c.kind === "scheduled" && s.remaining.count > 1 && "　" + remainingText(s)}
        </p>
      )}
      {!detail && s.state === "paused" && c.kind !== "paused" && <p>休止中</p>}
      {!detail && c.kind === "unconfirmed" && c.settlement && (
        <p>
          最終精算　{c.settlement.on}　{money(c.settlement.price)}
        </p>
      )}
      {detail && cancelled && c.kind === "scheduled" && c.on === s.local_today && (
        <p>本日分を含む予定額です。</p>
      )}
      {detail && cancelled && c.kind === "unconfirmed" && (
        <p>通常請求が分かるまで総額は未確定です。</p>
      )}
      <Deadlines s={s} detail={detail} />
      {s.next_price_change && (
        <p>
          {s.next_price_change.on}から {changeRate(s.next_price_change)}
        </p>
      )}
      {s.service_end && <p>最終利用日　{s.service_end}</p>}
      {s.next_renewal && !combined && <p>次回更新　{s.next_renewal}</p>}
      {detail && (
        <>
          {rows && rows.length > 0 && (
            <div className="divide-y rounded-xl border px-3">
              {rows.map((row) => (
                <div
                  key={row.on}
                  className="flex flex-wrap items-center justify-between gap-2 py-3 tabular-nums"
                >
                  <span>
                    {row.source === "settlement"
                      ? "最終精算　"
                      : isLastRegular(row)
                        ? "最後の通常請求　"
                        : ""}
                    {row.on}　{money(row.price)}
                  </span>
                  {rowActions(row)}
                  {!(row.replaces_on && change) &&
                    row.source !== "settlement" &&
                    !isLastRegular(row) && (
                      <span className="text-muted-foreground">{sourceLabel[row.source]}</span>
                    )}
                </div>
              ))}
            </div>
          )}
          {showLast && (
            <p>
              {isLastRegular(last) ? "最後の通常請求" : sourceLabel[last.source]}　{last.on}　
              {money(last.price)}
            </p>
          )}
          {showSettlement && (
            <p>
              最終精算　{settlement.on}　{money(settlement.amount)}
            </p>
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
          {!cancelled && s.remaining.count > 0 && (
            <p className="border-t pt-3">
              {remainingText(s)}
              {c.kind === "scheduled" && c.on === s.local_today && "（本日分を含む）"}
            </p>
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

function Deadlines({ s, detail }: { s: Summary; detail?: Detail }) {
  const c = s.next_charge;
  const related = c.kind === "scheduled" ? c.related_deadline : null;
  const format = (at: string) => formatDeadline(at, s.zone, s.day_ends.includes(at));
  const expired = (at: string) => Date.parse(at) <= Date.parse(s.as_of);
  const planned = s.cancel_on;
  const near =
    related && (detail || s.cancel_on || Date.parse(s.as_of) >= Date.parse(related.show_from));
  const elapsed = s.elapsed_deadline;
  const checkPlan =
    planned && (planned < s.local_today || (s.plan_deadline && expired(s.plan_deadline)));
  const showUpcoming =
    s.next_deadline && s.next_deadline !== related?.at && s.next_deadline !== s.renewal_deadline;
  return (
    <>
      {near && related && (
        <p className="rounded-xl bg-secondary p-3">
          {related.basis === "trial" ? "無料期間の解約期限" : "今回の解約期限"}
          {"　"}
          {format(related.at)}
          {expired(related.at) && <span className="whitespace-nowrap">（期限経過）</span>}
        </p>
      )}
      {detail?.terms.trial && <p>無料期間の最終日　{detail.terms.trial.last_day}</p>}
      {elapsed && elapsed !== related?.at && elapsed !== s.renewal_deadline && (
        <p>
          解約期限　{format(elapsed)}
          <span className="whitespace-nowrap">（期限経過）</span>
        </p>
      )}
      {planned &&
        !checkPlan &&
        [related?.at, s.renewal_deadline, s.next_deadline, elapsed].some(
          (at) => at && planned > deadlineDay(at, s.zone, s.day_ends.includes(at)),
        ) && <p className="text-destructive">この予定日では解約期限に間に合いません。</p>}
      {planned && (
        <div className="font-medium">
          <p>
            {checkPlan ? "手続き状況を確認　解約予定日 " : "解約予定　"}
            {planned}
          </p>
          {s.plan_deadline &&
            ![elapsed, related?.at, s.renewal_deadline, s.next_deadline].includes(
              s.plan_deadline,
            ) && (
              <p>
                解約期限　{format(s.plan_deadline)}
                {expired(s.plan_deadline) && "（期限経過）"}
              </p>
            )}
          {detail && s.plan_notice && !checkPlan && (
            <p className="text-xs">
              {expired(s.plan_notice)
                ? "通知開始時刻を過ぎています。未送信の場合はすぐに届くことがあります。"
                : "通知予定　" +
                  formatDualTimezoneLabel(s.plan_notice, s.zone, detectUserTimezone(), true)}
            </p>
          )}
        </div>
      )}
      {s.renewal_deadline && s.renewal_deadline !== related?.at && (
        <p>
          更新の解約期限　{format(s.renewal_deadline)}
          {expired(s.renewal_deadline) && "（期限経過）"}
        </p>
      )}
      {showUpcoming &&
        s.next_deadline &&
        (detail || !near) &&
        (checkPlan ||
        elapsed ||
        (related && expired(related.at)) ||
        (s.renewal_deadline && expired(s.renewal_deadline)) ? (
          detail && (
            <details>
              <summary>この先の予定</summary>次の解約期限　{format(s.next_deadline)}
            </details>
          )
        ) : (
          <p>次の解約期限　{format(s.next_deadline)}</p>
        ))}
    </>
  );
}
