import { createContext, useContext } from "react";
import type { Money } from "../api/contracts-api";
import {
  cycleForDate,
  effectiveRenewal,
  moveFirst,
  plusDays,
  type Draft,
  type Period,
} from "../model/contract-form";
import { Input } from "@/shared/ui/input";
import { Button } from "@/shared/ui/button";
import { CurrencyCombobox } from "@/shared/ui/currency-combobox";
import { listTimezones } from "@/shared/lib/timezone";
const zones = listTimezones();
export const FieldErrors = createContext<Record<string, string>>({});
export function Field({
  label,
  name,
  value,
  set,
  type = "text",
}: {
  label: string;
  name: string;
  value: string;
  set: (value: string) => void;
  type?: string;
}) {
  const error = useContext(FieldErrors)[name];
  return (
    <label className="grid min-w-0 gap-1.5 text-sm">
      {label}
      <Input
        aria-invalid={!!error}
        aria-describedby={error ? "error-" + name : undefined}
        className="min-w-0 scroll-m-32"
        name={name}
        type={type}
        value={value}
        onChange={(e) => set(e.target.value)}
      />
      {error && (
        <span className="text-destructive" id={"error-" + name}>
          {error}
        </span>
      )}
    </label>
  );
}
export function Choice<T extends string>({
  label,
  value,
  set,
  options,
  disabledOption,
  name,
}: {
  label: string;
  value: T;
  set: (v: T) => void;
  options: Record<T, string>;
  disabledOption?: T;
  name?: string;
}) {
  const error = useContext(FieldErrors)[name ?? ""];
  return (
    <label className="grid min-w-0 gap-1.5 text-sm">
      {label}
      <select
        name={name}
        aria-invalid={!!error}
        aria-describedby={error ? "error-" + name : undefined}
        className="h-11 w-full rounded-xl border bg-background px-2"
        value={value}
        onChange={(e) => set(e.target.value as T)}
      >
        {Object.entries<string>(options).map(([k, v]) => (
          <option key={k} disabled={k === disabledOption} value={k}>
            {v}
          </option>
        ))}
      </select>
      {error && (
        <span id={"error-" + name} className="text-destructive">
          {error}
        </span>
      )}
    </label>
  );
}
export function Price({
  label,
  name,
  value,
  set,
}: {
  label: string;
  name: string;
  value: Money;
  set: (v: Money) => void;
}) {
  return (
    <div className="grid grid-cols-[minmax(0,1fr)_7rem] items-end gap-2">
      <Field
        name={name}
        label={label}
        value={value.amount}
        set={(amount) => set({ ...value, amount })}
      />
      <CurrencyCombobox
        value={value.currency}
        onValueChange={(currency) => set({ ...value, currency })}
      />
    </div>
  );
}
export function Cycle({
  value: p,
  set,
  prefix,
}: {
  value: Period;
  set: (p: Period) => void;
  prefix: string;
}) {
  return (
    <div
      className={
        p.kind === "months"
          ? "grid grid-cols-[minmax(0,0.6fr)_minmax(0,1fr)_minmax(0,1.25fr)] items-start gap-2"
          : "grid grid-cols-2 gap-3"
      }
    >
      <Field
        label="間隔"
        name={prefix + ".every"}
        value={p.every}
        set={(every) => set({ ...p, every })}
      />
      <Choice
        name={prefix + ".kind"}
        label="周期"
        value={p.kind}
        set={(kind) => set({ ...p, kind })}
        options={{ days: "日ごと", weeks: "週ごと", months: "か月ごと", years: "年ごと" }}
      />
      {p.kind === "years" && (
        <Choice
          name={prefix + ".month"}
          label="指定月"
          value={p.month}
          set={(month) => set({ ...p, month })}
          options={{
            "": "同じ月",
            ...Object.fromEntries(
              Array.from({ length: 12 }, (_, i) => [String(i + 1), i + 1 + "月"]),
            ),
          }}
        />
      )}
      {(p.kind === "months" || p.kind === "years") && (
        <Choice
          name={prefix + ".day"}
          label="指定日"
          value={p.kind === "years" ? p.annualDay : p.day}
          set={(day) => set(p.kind === "years" ? { ...p, annualDay: day } : { ...p, day })}
          options={{
            "": "同じ日",
            ...Object.fromEntries(
              Array.from({ length: 31 }, (_, i) => [String(i + 1), i + 1 + "日"]),
            ),
            ...(p.kind === "months" ? { end: "月末" } : {}),
          }}
        />
      )}
    </div>
  );
}
export function TermsFields({
  d,
  patch,
  existing,
}: {
  d: Draft;
  patch: (v: Partial<Draft>) => void;
  existing: boolean;
}) {
  function text(
    key:
      | "title"
      | "notes"
      | "start"
      | "end"
      | "following"
      | "renewOn"
      | "at"
      | "days"
      | "time"
      | "target"
      | "trialAt"
      | "trialHours",
    label: string,
    type = "text",
  ) {
    return (
      <Field name={key} label={label} type={type} value={d[key]} set={(v) => patch({ [key]: v })} />
    );
  }
  const suggest = plusDays(d.last, 1);
  return (
    <>
      {text("title", "サービス名")}
      <Price
        name="price"
        label="通常料金（任意）"
        value={d.price}
        set={(price) => patch({ price })}
      />
      <Choice
        name="frequency"
        label="請求"
        value={d.frequency}
        options={{ recurring: "繰り返し", once: "単発", unspecified: "請求日未設定" }}
        set={(frequency) =>
          patch({
            frequency,
            changedCycle: frequency !== "unspecified",
          })
        }
      />
      {d.frequency !== "unspecified" && (
        <Field
          name="on"
          label={
            d.frequency === "once"
              ? "請求日"
              : d.first
                ? "初回請求日"
                : existing && d.changedCycle
                  ? "登録時の請求基準日"
                  : "次回請求日"
          }
          type="date"
          value={d.on}
          set={(on) => {
            patch({ on, cycle: d.separate ? d.cycle : cycleForDate(d.cycle, on) });
          }}
        />
      )}
      {d.frequency === "recurring" && (
        <>
          <label>
            <input
              type="checkbox"
              checked={d.first}
              onChange={(e) =>
                patch({
                  first: e.target.checked,
                  separate: (existing || e.target.checked) && d.separate,
                })
              }
            />{" "}
            これが初回請求
          </label>
          <Cycle
            prefix="cycle"
            value={d.cycle}
            set={(cycle) => patch({ cycle, changedCycle: true })}
          />
          {(d.first || existing) && (
            <label>
              <input
                type="checkbox"
                checked={d.separate}
                onChange={(e) =>
                  patch({
                    separate: e.target.checked,
                    cycle: cycleForDate(d.cycle, e.target.checked ? d.following : d.on),
                  })
                }
              />{" "}
              次の回の日付を指定する
            </label>
          )}
          {d.separate && (
            <Field
              name="following"
              label="次の回の請求日"
              type="date"
              value={d.following}
              set={(following) => patch({ following, cycle: cycleForDate(d.cycle, following) })}
            />
          )}
        </>
      )}
      <Discounts d={d} patch={patch} />
      <div className="flex flex-wrap gap-2">
        {!d.trial && (
          <Button type="button" variant="outline" size="sm" onClick={() => patch({ trial: true })}>
            無料期間を追加
          </Button>
        )}
        {d.limit === "none" && (
          <Button
            type="button"
            size="sm"
            variant="outline"
            onClick={() =>
              patch({
                limit:
                  effectiveRenewal(d.frequency, d.renewal) === "none"
                    ? "absolute"
                    : "before_renewal",
              })
            }
          >
            解約期限を追加
          </Button>
        )}
      </div>
      {d.trial && (
        <fieldset className="grid gap-3 rounded-xl border p-4">
          <legend>無料期間</legend>
          <Field
            name="last"
            label="無料最終日"
            type="date"
            value={d.last}
            set={(last) => patch({ last })}
          />
          {suggest &&
            d.frequency !== "once" &&
            (!d.on || d.on <= d.last || d.frequency === "unspecified") && (
              <Button
                type="button"
                variant="outline"
                size="sm"
                onClick={() => patch(moveFirst(d, suggest))}
              >
                {suggest}を初回請求日にする
              </Button>
            )}
          <Choice
            label="無料期間中の解約期限"
            value={d.trialLimit}
            set={(trialLimit) => patch({ trialLimit })}
            options={{
              none: "未設定",
              absolute: "日時を指定",
              before_end: "無料最終日の終了から逆算",
            }}
          />
          {d.trialLimit === "absolute" && text("trialAt", "期限", "datetime-local")}
          {d.trialLimit === "before_end" && text("trialHours", "終了の何時間前")}
          <Button
            type="button"
            variant="ghost"
            size="sm"
            onClick={() => patch({ trial: false, trialLimit: "none" })}
          >
            無料期間を外す
          </Button>
        </fieldset>
      )}
      {d.limit !== "none" && (
        <fieldset className="grid gap-3 rounded-xl border p-4">
          <legend>解約期限</legend>
          <Choice
            label="期限の基準"
            value={d.limit as Draft["limit"]}
            set={(limit) => patch({ limit })}
            options={{
              none: "期限を外す",
              absolute: "日時を指定",
              before_renewal: "更新日から逆算",
            }}
          />
          {d.limit === "absolute" ? (
            text("at", "解約期限", "datetime-local")
          ) : (
            <>
              {text("days", "更新日の何日前")}
              {text("time", "時刻（空欄ならその日まで）", "time")}
              {text("target", "対象月（毎回なら空欄）")}
            </>
          )}
        </fieldset>
      )}
      <details className="rounded-xl border p-4">
        <summary className="cursor-pointer">その他の条件・更新日</summary>
        <div className="mt-4 grid gap-3">
          <Choice
            name="renewal"
            label="更新"
            value={effectiveRenewal(d.frequency, d.renewal)}
            disabledOption={d.frequency === "recurring" ? undefined : "with_billing"}
            set={(renewal) => patch({ renewal })}
            options={{
              none: "更新なし",
              with_billing: "請求と同時に更新",
              independent: "請求と別の日に更新",
            }}
          />
          {d.renewal === "independent" && (
            <>
              <Field
                name="renewOn"
                label="最初の更新日"
                type="date"
                value={d.renewOn}
                set={(renewOn) =>
                  patch({ renewOn, renewCycle: cycleForDate(d.renewCycle, renewOn) })
                }
              />
              <Cycle
                prefix="renewCycle"
                value={d.renewCycle}
                set={(renewCycle) => patch({ renewCycle })}
              />
            </>
          )}
          {text("start", "利用開始日", "date")}
          {text("end", "最終利用日", "date")}
          <label className="grid gap-1">
            タイムゾーン
            <select
              className="h-11 w-full rounded-xl border bg-background px-2"
              value={d.zone}
              onChange={(e) => patch({ zone: e.target.value })}
            >
              {[...new Set([d.zone, ...zones])].map((zone) => (
                <option key={zone}>{zone}</option>
              ))}
            </select>
          </label>
        </div>
      </details>
      <label className="grid gap-1">
        メモ
        <textarea
          className="rounded-xl border p-3"
          value={d.notes}
          onChange={(e) => patch({ notes: e.target.value })}
        />
      </label>
    </>
  );
}

export function Discounts({ d, patch }: { d: Draft; patch: (v: Partial<Draft>) => void }) {
  return (
    <>
      {" "}
      {d.limited.map((row, i) => (
        <div className="grid gap-3 rounded-xl bg-secondary p-3" key={i}>
          <Price
            label={"限定料金 " + (i + 1)}
            name={"price" + i}
            value={row.price}
            set={(price) =>
              patch({ limited: d.limited.map((v, j) => (i === j ? { ...v, price } : v)) })
            }
          />
          <Field
            label="適用する請求回数"
            name={"cycles" + i}
            value={row.cycles}
            set={(cycles) =>
              patch({ limited: d.limited.map((v, j) => (i === j ? { ...v, cycles } : v)) })
            }
          />
          <Button
            type="button"
            size="sm"
            variant="outline"
            onClick={() => patch({ limited: d.limited.filter((_, j) => i !== j) })}
          >
            この限定料金を削除
          </Button>
        </div>
      ))}
      {d.frequency === "recurring" && (
        <Button
          type="button"
          variant="outline"
          size="sm"
          onClick={() =>
            patch({
              limited: [
                ...d.limited,
                { price: { amount: "", currency: d.price.currency }, cycles: "1" },
              ],
            })
          }
        >
          割引を追加
        </Button>
      )}
    </>
  );
}
