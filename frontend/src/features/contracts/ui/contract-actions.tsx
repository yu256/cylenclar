import { Button } from "@/shared/ui/button";
import { useState } from "react";
import { money, type Detail, type Regular, type Money, type Charge } from "../api/contracts-api";
import {
  asMoney,
  required,
  cadence,
  cycleForDate,
  FieldError,
  pricing,
  type Draft,
  type Period,
} from "../model/contract-form";
import { Choice, Cycle, Field, Discounts, Price } from "./Fields";

export const actions = {
  create: "契約を登録",
  edit: "登録内容を訂正",
  plan: "解約予定を設定",
  clear_plan: "解約予定を取り消す",
  pause: "休止を記録",
  resume: "利用を再開",
  undo_pause: "休止の記録を取り消す",
  cancel: "解約を記録",
  correct_remaining: "残りの請求を変更",
  clear_cancellation: "解約記録を取り消す",
  change_schedule: "今後の請求を変更",
  delete: "契約を削除",
};
export type Action = keyof typeof actions;
export function useRemaining(old: Detail | null, action: Action, preview: Detail | null) {
  const [last, setLast] = useState(old?.cancellation?.last_service_day ?? "");
  const [choice, setRegular] = useState<Regular["kind"] | undefined>(
    old?.cancellation?.regular.kind,
  );
  const inheritedEnd = old?.terms.service_end;
  const effectiveEnd = preview?.summary.service_end;
  const propose =
    action === "cancel" &&
    !!(last || inheritedEnd) &&
    old?.summary.state === "active" &&
    old.terms.billing.kind !== "unspecified" &&
    !choice;
  const regular = choice ?? (propose ? "until_service_end" : "unknown");
  const lastRows = preview?.last_charges ?? [];
  const dates = [
    ...new Set(
      [...(old?.charges ?? []), ...(preview?.reference_charges ?? []), ...lastRows]
        .filter((c) => c.source !== "settlement")
        .map((c) => c.on),
    ),
  ].sort();
  function throughDate(on?: string) {
    if (on) setThrough(on);
    setRegular(on ? "through" : "none");
  }
  const [through, setThrough] = useState(
    old?.cancellation?.regular.kind === "through"
      ? old.cancellation.regular.on
      : (old?.summary.local_today ?? ""),
  );
  const [settle, setSettle] = useState(!!old?.cancellation?.settlement);
  const [replace, setReplace] = useState(false);
  const [settleOn, setSettleOn] = useState(old?.cancellation?.settlement?.on ?? "");
  const [amount, setAmount] = useState<Money>(
    old?.cancellation?.settlement?.amount ?? {
      amount: "",
      currency: old?.terms.pricing?.ongoing.currency ?? "JPY",
    },
  );
  const [editRemaining, setEditRemaining] = useState(false);
  const settlementForm = action === "cancel" || action === "correct_remaining" || editRemaining;
  function remainingFields(previewing: boolean) {
    if (!previewing && propose && !(settle && replace))
      throw new FieldError(
        "regular",
        "最終利用日までの予測を確認し、残る通常請求を選んでください。",
      );
    return {
      ...(!editRemaining ? { last_service_day: last || null } : {}),
      regular:
        settle && replace
          ? { kind: "replace_on_settlement" }
          : regular === "through"
            ? { kind: regular, on: required(through, "through") }
            : { kind: regular },
      settlement: settle
        ? {
            on: required(settleOn, "settleOn"),
            amount: amount.amount ? asMoney(amount, "amount") : null,
          }
        : null,
    };
  }

  return {
    editing: editRemaining,
    command: remainingFields,
    fields: (
      <>
        {action === "edit" && old?.cancellation && (
          <label>
            <input
              type="checkbox"
              checked={editRemaining}
              onChange={(e) => setEditRemaining(e.target.checked)}
            />{" "}
            残る請求と最終精算も一緒に訂正する
          </label>
        )}
        {settlementForm && (
          <>
            {!editRemaining && (
              <Field
                name="last"
                type="date"
                value={last}
                set={setLast}
                label={
                  inheritedEnd
                    ? "最終利用日（空欄なら契約の利用終了日 " + inheritedEnd + " に連動）"
                    : "最終利用日（不明なら空欄）"
                }
              />
            )}
            {!(settle && replace) && (
              <>
                {propose && (
                  <Button
                    type="button"
                    variant="outline"
                    name="regular"
                    onClick={() => setRegular("until_service_end")}
                  >
                    予測どおり最終利用日まで含める
                  </Button>
                )}
                <Choice
                  label={propose ? "残る通常請求（予測）" : "残る通常請求"}
                  value={regular}
                  set={(v: Regular["kind"]) => setRegular(v)}
                  options={{
                    unknown: "未確認",
                    none: "なし",
                    until_service_end: "最終利用日当日まで",
                    through: "最後の請求日を指定",
                  }}
                />
                {regular === "until_service_end" &&
                  effectiveEnd &&
                  lastRows.at(-1)?.on === effectiveEnd && (
                    <Button
                      type="button"
                      variant="outline"
                      onClick={() => throughDate(lastRows.at(-2)?.on)}
                    >
                      {effectiveEnd}の請求を除く
                    </Button>
                  )}
                {dates.length > 0 && (
                  <details>
                    <summary>最後の通常請求を選ぶ</summary>
                    {dates.map((day) => (
                      <Button
                        key={day}
                        type="button"
                        variant="outline"
                        onClick={() => throughDate(day)}
                      >
                        {day}まで
                      </Button>
                    ))}
                  </details>
                )}
              </>
            )}
            {!(settle && replace) && regular === "through" && (
              <Field
                name="through"
                label="最後の請求日（当日を含む）"
                type="date"
                value={through}
                set={setThrough}
              />
            )}
            <label>
              <input
                type="checkbox"
                checked={settle}
                onChange={(e) => setSettle(e.target.checked)}
              />{" "}
              最終精算を追加する
            </label>
            {settle && (
              <>
                <Field
                  name="settleOn"
                  label="精算日"
                  type="date"
                  value={settleOn}
                  set={setSettleOn}
                />
                <Price
                  label="精算額（未定なら空欄）"
                  value={amount}
                  set={setAmount}
                  name="amount"
                />
                <p>
                  <label>
                    <input
                      type="checkbox"
                      checked={replace}
                      onChange={(e) => setReplace(e.target.checked)}
                    />{" "}
                    精算日の通常請求をこの精算に置き換え、それより前の通常請求を残す
                  </label>
                </p>
                <p>独立して続く分割払いは別の契約で登録してください。</p>
              </>
            )}
          </>
        )}
      </>
    ),
  };
}

export function useSchedule(
  old: Detail | null,
  action: Action,
  selected: Charge | undefined,
  d: Draft,
  patch: (v: Partial<Draft>) => void,
) {
  const [on, setOn] = useState(selected?.on ?? "");
  const [override, setOverride] = useState(false);
  const cycle = d.cycle;
  const setCycle = (v: Period) => patch({ cycle: v });
  function command() {
    const cmd: Record<string, unknown> = {};
    if (action === "change_schedule") {
      cmd.replaces_on = selected?.on;
      cmd.new_on = required(on, "on");
      cmd.cadence = cadence(cycle, on, "cycle");
    }
    if (action === "resume") {
      cmd.billing =
        d.frequency === "recurring"
          ? {
              kind: "recurring",
              origin: { kind: "known_charge", on: required(on, "on") },
              following: { cadence: cadence(cycle, on, "cycle") },
            }
          : d.frequency === "once"
            ? { kind: "once", on: required(on, "on") }
            : { kind: "unspecified" };
      if (d.renewal === "independent")
        cmd.renewal = {
          kind: "independent",
          first: required(d.renewOn, "renewOn"),
          cadence: cadence(d.renewCycle, d.renewOn, "renewCycle"),
        };
    }
    if (override) {
      const confirmed = pricing(d);
      if (!confirmed) throw new FieldError("price", "確認した通常料金を入力してください。");
      cmd.confirmed_pricing = confirmed;
    }

    return cmd;
  }
  return {
    command,
    fields: (
      <>
        {selected && <p>{selected.on}の請求から変更します。それより前の請求日は変更しません。</p>}
        {d.frequency !== "unspecified" && (
          <Field
            name="on"
            label="新しい請求日"
            type="date"
            value={on}
            set={(value) => {
              setOn(value);
              setCycle(cycleForDate(cycle, value));
            }}
          />
        )}
        {d.frequency === "recurring" && <Cycle prefix="cycle" value={cycle} set={setCycle} />}
        <label>
          <input
            type="checkbox"
            checked={override}
            onChange={(e) => {
              setOverride(e.target.checked);
            }}
          />{" "}
          残りの割引回数と料金を自分で指定する
        </label>
        {!override && old?.suggested_pricing && (
          <p>
            {action === "resume" ? "再開後" : "次回から"}　
            {old.suggested_pricing.limited.map(
              (l) => money(l.price) + "が残り" + l.cycles + "回、",
            )}
            通常料金 {money(old.suggested_pricing.ongoing)}
          </p>
        )}
        {override && (
          <>
            <p>
              {action === "resume"
                ? "再開後の最初の請求から適用します。本日分を残した場合も回数に含めません。"
                : "変更前に残す請求も回数に含めてください。"}
            </p>
            <Price
              name="price"
              label="通常料金"
              value={d.price}
              set={(price) => patch({ price })}
            />
            <Discounts d={d} patch={patch} />
          </>
        )}
        {action === "resume" && d.renewal === "independent" && (
          <Field
            name="renewOn"
            label="更新日"
            type="date"
            value={d.renewOn}
            set={(renewOn) =>
              patch({ renewOn, renewCycle: { ...d.renewCycle, day: "", month: "" } })
            }
          />
        )}
      </>
    ),
  };
}
