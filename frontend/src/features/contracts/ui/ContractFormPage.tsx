import { useEffect, useRef, useState } from "react";
import { Link, useLoaderData, useNavigate, useSearchParams } from "react-router";
import {
  getContract,
  money,
  occurrences,
  formatOccurrenceKindLabel,
  type Charge,
  type Detail,
  type Money,
  type Regular,
} from "../api/contracts-api";
import {
  asMoney,
  build,
  cadence,
  draft,
  FieldError,
  period,
  pricing,
  plusDays,
  required,
  same,
  type Draft,
} from "../model/contract-form";
import { Choice, Cycle, Field, Price, TermsFields, Discounts } from "./Fields";
import { Forecast, nextText, useRefresh } from "./Forecast";
import { ApiError, requestJson } from "@/shared/lib/http";
import { Button } from "@/shared/ui/button";
import { Card } from "@/shared/ui/card";
import { Switch } from "@/shared/ui/switch";
import type { CalendarItem } from "@/features/calendar";
import { detectUserTimezone } from "@/shared/lib/timezone";
import { formatDualTimezoneLabel } from "@/shared/lib/datetime";

const actions = {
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
type Action = keyof typeof actions;
function explain(e: unknown) {
  if (e instanceof FieldError) return e.message;
  if (e instanceof ApiError) {
    const issue = e.issues[0];
    if (issue) {
      const errors: Record<string, string> = {
        invalid_final_charge: "実際の請求日を最終請求日に指定してください。",
        invalid_settlement: "精算日は最後に残す請求より後にしてください。",
        invalid_anchor: "指定日と基準日が一致しません。",
        invalid_following: "後続の請求日を確認してください。",
        date_out_of_range: "日付の範囲を超えています。間隔を確認してください。",
        requires_recurrence: "限定料金には繰り返し請求が必要です。",
        requires_renewal: "更新日を指定するか、期限の基準を変更してください。",
        invalid_amount: "金額を確認してください。",
        confirmation_required: "精算の削除を確認してください。",
        invalid_month: "対象月は月・年の周期で指定してください。",
        invalid_replacement: "変更できるのは直近の請求か、その次の請求です。",
        invalid_resume: "再開する請求日を確認してください。",
        invalid_time: "この地域で有効な日時を指定してください。",
      };
      return errors[issue.code] ?? "入力内容を確認してください（" + issue.path + "）";
    }
    if (e.status === 409) return "契約の版または日付が変わりました。最新の内容と比較してください。";
    if (e.status === 404) return "契約が見つかりません。";
  }
  return "通信に失敗しました。入力は保持しています。";
}
function History({ detail }: { detail: Detail }) {
  const [rows, setRows] = useState<CalendarItem[]>([]);
  const [from, setFrom] = useState(detail.summary.local_today);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  async function load() {
    setBusy(true);
    const until = plusDays(from, 366);
    try {
      const res = await occurrences(detail.id, from, until);
      setRows([...rows, ...res.items]);
      setFrom(until);
      setError(res.items.length ? "" : "この期間に予定はありません。");
    } catch (e) {
      setError(explain(e));
    } finally {
      setBusy(false);
    }
  }
  return (
    <div className="space-y-3">
      {rows.map((row) => (
        <div
          className="flex flex-wrap justify-between gap-2 border-b pb-2 text-sm"
          key={row.calendar_item_id}
        >
          <span>
            {row.time.kind === "date"
              ? row.time.date
              : formatDualTimezoneLabel(row.time.utc_at, row.time.zone, detectUserTimezone())}
          </span>
          <span>
            {row.source === "settlement"
              ? "最終精算"
              : row.occurrence_kind && formatOccurrenceKindLabel(row.occurrence_kind)}{" "}
            {row.source && money(row.price ?? null)}
          </span>
        </div>
      ))}
      {error && <p>{error}</p>}
      <Button variant="outline" disabled={busy} onClick={() => void load()}>
        {from}からの予定をさらに表示
      </Button>
    </div>
  );
}
export function ContractFormPage() {
  const data = useLoaderData<Detail | null>();
  const [params] = useSearchParams();
  return <ContractScreen key={data?.id ?? "new"} record={data} date={params.get("date") ?? ""} />;
}

function ContractScreen({ record, date }: { record: Detail | null; date: string }) {
  const [editing, setEditing] = useState<Action | null>(record ? null : "create");
  const [selected, setSelected] = useState<Charge>();
  const [base, setBase] = useState(record);
  const [notice, setNotice] = useState(record?.recurring_notice_enabled ?? true);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  useRefresh(record ? [record.summary] : [], !editing);
  function begin(action: Action, c?: Charge) {
    setBase(record);
    setSelected(c);
    setEditing(action);
  }
  if (editing)
    return (
      <Editor
        old={base}
        action={editing}
        date={date}
        selected={selected}
        close={() => setEditing(null)}
      />
    );
  if (!record) return null;
  const s = record.summary;
  const button = (action: Action, label?: string) => (
    <Button variant="outline" onClick={() => begin(action)}>
      {label ?? actions[action]}
    </Button>
  );
  async function toggle(current: Detail, enabled: boolean) {
    setBusy(true);
    setError("");
    try {
      const response = await requestJson<{ enabled: boolean }>(
        "/contracts/" + current.id + "/recurring-notice",
        { method: "PUT", body: JSON.stringify({ enabled }) },
      );
      setNotice(response.enabled);
    } catch (e) {
      try {
        setNotice((await getContract(current.id)).recurring_notice_enabled);
      } catch {
        setError("設定の保存結果を確認できません。");
      }
      if (e instanceof ApiError) setError(explain(e));
    } finally {
      setBusy(false);
    }
  }
  return (
    <div className="mx-auto grid max-w-5xl gap-5 lg:grid-cols-2">
      <Card className="app-panel h-fit gap-5 p-6">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h1 className="text-2xl font-semibold">{record.title}</h1>
          {button("edit", "条件を訂正")}
        </div>
        <Forecast s={s} detail={record} change={(c) => begin("change_schedule", c)} />
        <History key={record.version} detail={record} />
      </Card>
      <div className="space-y-5">
        <Card className="app-panel gap-4 p-5">
          <h2 className="text-lg font-semibold">手続きの記録</h2>
          <div className="flex flex-wrap gap-2">
            {s.state === "cancelled" ? (
              <>
                {button("correct_remaining")}
                {button("clear_cancellation")}
                {!s.paused_since &&
                  (!s.service_end || s.service_end >= s.local_today) &&
                  record.terms.renewal.kind !== "none" &&
                  button("clear_cancellation", "自動更新の再開を記録")}
              </>
            ) : (
              <>
                {button("plan", s.cancel_on ? "予定を変更" : "解約予定を立てる")}
                {s.cancel_on && button("clear_plan")}
                {button("cancel", "手続き済みを記録")}
                {s.state === "paused" ? (
                  <>
                    {button("resume")}
                    {button("undo_pause")}
                  </>
                ) : (
                  button("pause")
                )}
              </>
            )}
          </div>
          <p className="text-sm text-muted-foreground">サービス側の契約は変更されません。</p>
        </Card>
        <Card className="app-panel gap-4 p-5 text-sm">
          <h2 className="text-lg font-semibold">契約条件</h2>
          {record.terms.trial && <p>無料最終日　{record.terms.trial.last_day}</p>}
          <p>
            通常料金　{record.terms.pricing ? money(record.terms.pricing.ongoing) : "金額未設定"}
          </p>
          {record.terms.billing.kind === "recurring" && (
            <>
              <p>
                {record.terms.billing.following.cadence.every}
                {
                  { months: "か月", days: "日", weeks: "週", years: "年" }[
                    record.terms.billing.following.cadence.kind
                  ]
                }
                ごと　{s.zone}
              </p>
              <label className="flex items-center justify-between gap-3">
                この契約の定期請求を知らせる
                <Switch
                  checked={notice}
                  disabled={busy}
                  onCheckedChange={(v) => void toggle(record, v)}
                />
              </label>
              <p className="text-muted-foreground">
                解約期限や初回請求には影響しません。再開前に通知時刻を迎えた定期請求は届きません。
              </p>
            </>
          )}
          {error && <p role="alert">{error}</p>}
          {record.notes && <p className="whitespace-pre-wrap">{record.notes}</p>}
          <Button variant="ghost" className="text-destructive" onClick={() => begin("delete")}>
            契約を削除
          </Button>
        </Card>
      </div>
    </div>
  );
}

function Editor({
  old,
  action,
  date,
  selected,
  close,
}: {
  old: Detail | null;
  action: Action;
  date: string;
  selected?: Charge;
  close: () => void;
}) {
  const navigate = useNavigate();
  const [id] = useState(() => old?.id ?? crypto.randomUUID());
  const [d, setD] = useState(() => draft(old, date));
  const patch = (v: Partial<Draft>) => setD((prev) => ({ ...prev, ...v }));
  const [keep, setKeep] = useState(!!d.on);
  const [confirmedTrial, setConfirmedTrial] = useState(false);
  const [on, setOn] = useState(
    selected?.on ??
      (action === "plan" ? old?.summary.cancel_on : null) ??
      old?.summary.local_today ??
      "",
  );
  const [cycle, setCycle] = useState(() =>
    period(
      old?.terms.billing.kind === "recurring" ? old.terms.billing.following.cadence : undefined,
    ),
  );
  const [override, setOverride] = useState(false);
  const [keepToday, setKeepToday] = useState(true);
  const [remove, setRemove] = useState(false);
  const [last, setLast] = useState(
    old?.cancellation?.last_service_day ?? old?.terms.service_end ?? "",
  );
  const [regular, setRegular] = useState<Regular["kind"]>(
    old?.cancellation?.regular.kind ?? "unknown",
  );
  const [through, setThrough] = useState(
    old?.cancellation?.regular.kind === "through"
      ? old.cancellation.regular.on
      : (old?.summary.local_today ?? ""),
  );
  const [settle, setSettle] = useState(!!old?.cancellation?.settlement);
  const [settleOn, setSettleOn] = useState(old?.cancellation?.settlement?.on ?? "");
  const [amount, setAmount] = useState<Money>(
    old?.cancellation?.settlement?.amount ?? { amount: "", currency: d.price.currency },
  );
  const [preview, setPreview] = useState<Detail | null>(null);
  const [error, setError] = useState("");
  const [server, setServer] = useState("");
  const [latest, setLatest] = useState<Detail>();
  const [busy, setBusy] = useState(false);
  const form = useRef<HTMLFormElement>(null);
  const sequence = useRef(0);
  const today = old?.summary.local_today;
  const due = old?.summary.next_charge.kind === "scheduled" && old.summary.next_charge.on === today;
  const trialOverlap =
    !!old?.terms.trial && d.trial && d.last > old.terms.trial.last_day && d.first && d.on <= d.last;
  const [editRemaining, setEditRemaining] = useState(false);
  const settlementForm = action === "cancel" || action === "correct_remaining" || editRemaining;
  function remainingFields() {
    return {
      regular:
        regular === "through"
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
  const edit = action === "create" || action === "edit";
  function payload(previewing: boolean) {
    const base = { id, expected_version: old?.version };
    if (edit) {
      if (!previewing && trialOverlap && !confirmedTrial)
        throw new FieldError("on", "無料期間中の初回請求日を確認してください。");
      const result = build(
        { ...d, notes: previewing ? (old?.notes ?? "") : d.notes },
        old,
        previewing,
      );
      if (editRemaining && result.command.changes)
        Object.assign(result.command.changes, remainingFields());
      return { body: { ...base, command: result.command }, warnings: result.omitted };
    }
    const cmd: Record<string, unknown> = { kind: action, local_today: today };
    if (action === "plan") cmd.on = required(on, "on");
    if (action === "pause" && due) cmd.keep_today = keepToday;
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
    if (settlementForm) {
      cmd.last_service_day = last || null;
      Object.assign(cmd, remainingFields());
    }
    if (action === "clear_cancellation") cmd.remove_settlement = remove;
    return { body: { ...base, command: cmd }, warnings: [] };
  }
  let key = "",
    warning = "";
  try {
    const result = payload(true);
    if (action !== "delete") key = JSON.stringify(result.body);
    warning = result.warnings.join(" ");
  } catch (e) {
    warning = explain(e);
  }
  useEffect(() => {
    const controller = new AbortController();
    const current = ++sequence.current;
    setPreview(null);
    setServer("");
    if (!key) return;
    const timer = setTimeout(() => {
      void requestJson<Detail>("/contracts/preview", {
        method: "POST",
        body: key,
        signal: controller.signal,
      })
        .then((value) => {
          if (current === sequence.current && !controller.signal.aborted) setPreview(value);
        })
        .catch((e: unknown) => {
          if (!controller.signal.aborted && current === sequence.current) setServer(explain(e));
        });
    }, 280);
    return () => {
      clearTimeout(timer);
      controller.abort();
    };
  }, [key]);
  function focus(name: string) {
    const field = form.current?.elements.namedItem(name);
    if (field instanceof HTMLElement) {
      const folder = field.closest("details");
      if (folder) folder.open = true;
      field.setAttribute("aria-invalid", "true");
      field.setAttribute("aria-describedby", "contract-error");
      field.focus();
      field.scrollIntoView({ block: "center" });
    }
  }
  async function save() {
    if (busy) return;
    setError("");
    let body;
    try {
      body = payload(false).body;
    } catch (e) {
      setError(explain(e));
      if (e instanceof FieldError) focus(e.field);
      return;
    }
    setBusy(true);
    const path = "/contracts/" + id;
    try {
      if (action === "delete") {
        await requestJson(path, {
          method: "DELETE",
          headers: { "If-Match": String(old?.version) },
        });
        await navigate("/contracts");
        return;
      }
      await requestJson<Detail>(old ? path : "/contracts", {
        method: old ? "PATCH" : "POST",
        body: JSON.stringify(body),
      });
      await navigate(path, { replace: true });
      close();
    } catch (e) {
      if (e instanceof ApiError && e.status === 422) {
        setError(explain(e));
        const path = e.issues[0]?.path ?? "";
        const limited = /limited\[(\d+)\]/.exec(path);
        focus(
          limited
            ? (path.endsWith("cycles") ? "cycles" : "price") + limited[1]
            : path.includes("renewal.cadence")
              ? "renewCycle.every"
              : path.includes("settlement.amount")
                ? "amount"
                : path.endsWith("amount")
                  ? "price"
                  : path.includes("every")
                    ? "cycle.every"
                    : path.includes("settlement")
                      ? "settleOn"
                      : "on",
        );
      } else {
        setError("保存結果を確認しています。");
        try {
          const current = await getContract(id);
          if (
            action !== "delete" &&
            preview &&
            current.version === (old?.version ?? 0) + 1 &&
            current.title === d.title.trim() &&
            current.notes === (d.notes.trim() || null) &&
            same(current.terms, preview.terms) &&
            same(current.cancellation, preview.cancellation) &&
            current.summary.state === preview.summary.state &&
            current.summary.cancel_on === preview.summary.cancel_on &&
            current.summary.paused_since === preview.summary.paused_since
          ) {
            await navigate(path, { replace: true });
            close();
            return;
          }
          setLatest(current);
          setError(explain(e));
        } catch (readError) {
          if (readError instanceof ApiError && readError.status === 404) {
            if (action === "delete") await navigate("/contracts");
            else
              setError(old ? "契約が見つかりません。" : "未登録です。同じIDで再度保存できます。");
          } else setError("保存結果を確認できません。通信が回復したら詳細を確認してください。");
        }
      }
    } finally {
      setBusy(false);
    }
  }
  function pendingPrice() {
    try {
      return d.price.amount ? money(asMoney(d.price, "price")) : "金額未定";
    } catch {
      return "金額を確認してください";
    }
  }
  const forecast = preview ? (
    <Forecast s={preview.summary} detail={preview} />
  ) : (
    <p>
      {edit && d.on
        ? d.on + "　" + pendingPrice() + "・以降は未計算"
        : key
          ? "計算中…"
          : "条件を入力してください"}
    </p>
  );
  return (
    <form
      ref={form}
      onInput={(e) => {
        if (e.target instanceof HTMLElement) {
          e.target.removeAttribute("aria-invalid");
          e.target.removeAttribute("aria-describedby");
        }
        setError("");
      }}
      noValidate
      className="mx-auto grid max-w-5xl items-start gap-5 pb-28 lg:grid-cols-[1.15fr_1fr] lg:pb-0"
      onSubmit={(e) => {
        e.preventDefault();
        void save();
      }}
    >
      <Card className="app-panel gap-5 p-5 text-sm sm:p-6">
        <h1 className="text-xl font-semibold">{actions[action]}</h1>
        {old && !edit && (
          <p>
            {old.title}　{nextText(old.summary)}
          </p>
        )}
        {edit && (
          <TermsFields
            d={d}
            patch={(v) => {
              if (v.last !== undefined || v.on !== undefined) setConfirmedTrial(false);
              patch(v);
            }}
            existing={!!old}
            keep={keep}
            setKeep={setKeep}
          />
        )}
        {trialOverlap && (
          <label>
            <input
              type="checkbox"
              checked={confirmedTrial}
              onChange={(e) => setConfirmedTrial(e.target.checked)}
            />{" "}
            無料期間中の初回請求日を{d.on}のままにする
          </label>
        )}
        {action === "pause" && due && (
          <label>
            <input
              type="checkbox"
              checked={keepToday}
              onChange={(e) => setKeepToday(e.target.checked)}
            />{" "}
            本日の請求を残す
          </label>
        )}
        {action === "undo_pause" && <p>休止していなかった場合の日程と料金に戻します。</p>}
        {action === "clear_cancellation" && old?.cancellation?.settlement && (
          <label>
            <input type="checkbox" checked={remove} onChange={(e) => setRemove(e.target.checked)} />{" "}
            {old.cancellation.settlement.on}の精算 {money(old.cancellation.settlement.amount)}{" "}
            も削除する
          </label>
        )}
        {action === "plan" && (
          <Field type="date" name="on" label="手続き予定日" value={on} set={setOn} />
        )}
        {(action === "change_schedule" || action === "resume") && (
          <>
            {selected && (
              <p>{selected.on}の請求から変更します。それより前の請求日は変更しません。</p>
            )}
            {d.frequency !== "unspecified" && (
              <Field name="on" label="新しい請求日" type="date" value={on} set={setOn} />
            )}
            {d.frequency === "recurring" && <Cycle prefix="cycle" value={cycle} set={setCycle} />}
            <label>
              <input
                type="checkbox"
                checked={override}
                onChange={(e) => {
                  setOverride(e.target.checked);
                  if (e.target.checked && !override) patch({ limited: [] });
                }}
              />{" "}
              残りの割引回数と料金を自分で指定する
            </label>
            {override && (
              <>
                <p>残す請求を含め、次の請求から適用する料金を指定してください。</p>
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
                set={(renewOn) => patch({ renewOn })}
              />
            )}
          </>
        )}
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
                label="最終利用日（不明なら空欄）"
              />
            )}
            <Choice
              label="残る通常請求"
              value={regular}
              set={setRegular}
              options={{
                unknown: "未確認",
                none: "なし",
                until_service_end: "最終利用日当日まで",
                through: "最後の請求日を指定",
              }}
            />
            {regular === "through" && (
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
                  通常請求と同じ日の精算なら、その前の請求までを残します。独立して続く分割払いは別の契約で登録してください。
                </p>
              </>
            )}
          </>
        )}
        {action === "delete" && <p>この契約と今後のお知らせを削除します。元に戻せません。</p>}
        {error && (
          <p id="contract-error" role="alert" className="text-destructive">
            {error}
          </p>
        )}
        {latest && (
          <div className="rounded-xl border p-3">
            <h2>最新の登録内容（版{latest.version}）</h2>
            <Forecast s={latest.summary} />
            <Link className="underline" to={"/contracts/" + id} reloadDocument>
              最新の契約を開く
            </Link>
          </div>
        )}
        {old ? (
          <Button type="button" variant="ghost" onClick={close}>
            変更を破棄して戻る
          </Button>
        ) : (
          <Link to="/contracts">一覧に戻る</Link>
        )}
      </Card>
      <aside className="space-y-4 lg:sticky lg:top-6">
        {action !== "delete" && (
          <Card className="app-panel gap-4 p-5">
            <h2 className="font-semibold">保存後の予定</h2>
            {old && (
              <p className="text-sm text-muted-foreground">変更前　{nextText(old.summary)}</p>
            )}
            {(warning || server) && <p className="text-sm text-destructive">{warning || server}</p>}
            <div aria-live="polite">{forecast}</div>
          </Card>
        )}
        <div className="fixed inset-x-0 bottom-0 z-40 flex items-center justify-between gap-2 border-t bg-background px-4 py-3 pb-[max(0.75rem,env(safe-area-inset-bottom))] shadow-lg lg:static lg:justify-end lg:rounded-2xl lg:border lg:shadow-none">
          <span className="truncate text-xs lg:hidden">
            {error || warning || server || (preview ? nextText(preview.summary) : "")}
          </span>
          <Button
            type="submit"
            disabled={
              busy ||
              !!latest ||
              (action === "clear_cancellation" && !!old?.cancellation?.settlement && !remove)
            }
            variant={action === "delete" ? "destructive" : "default"}
          >
            {busy
              ? "確認中…"
              : action === "delete"
                ? "削除する"
                : edit && (d.frequency === "unspecified" || (!d.on && d.frequency !== "once"))
                  ? "請求日未設定で保存"
                  : "保存する"}
          </Button>
        </div>
      </aside>
    </form>
  );
}
