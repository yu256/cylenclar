import { useEffect, useLayoutEffect, useRef, useState } from "react";
import {
  Link,
  useRevalidator,
  useLoaderData,
  useNavigate,
  useNavigation,
  useSearchParams,
} from "react-router";
import { getContract, money, occurrences, type Charge, type Detail } from "../api/contracts-api";
import {
  asMoney,
  build,
  draft,
  FieldError,
  fieldForIssue,
  plusDays,
  required,
  reconcile,
  changedFields,
  type Draft,
} from "../model/contract-form";
import {
  buildOccurrenceDisplayGroups,
  formatOccurrenceDisplayGroupLabel,
  formatOccurrenceTime,
  contractHistoryRows,
} from "../model/occurrence-display";
import { actions, type Action, useRemaining, useSchedule } from "./contract-actions";
import { FieldErrors, Field, TermsFields } from "./Fields";
import { Forecast, nextText, useRefresh, changeText, remainingText } from "./Forecast";
import { ApiError, requestJson } from "@/shared/lib/http";
import { Button } from "@/shared/ui/button";
import { Card } from "@/shared/ui/card";
import { Switch } from "@/shared/ui/switch";
import type { CalendarItem } from "@/features/calendar";
import { detectUserTimezone } from "@/shared/lib/timezone";

function explain(e: unknown) {
  if (e instanceof FieldError) return e.message;
  if (e instanceof ApiError) {
    const issue = e.issues[0];
    if (issue) {
      const errors: Record<string, string> = {
        invalid_final_charge: "実際の請求日を最終請求日に指定してください。",
        invalid_settlement: "精算日は最後に残す請求より後にしてください。",
        invalid_anchor: "指定した月日が基準日と一致しません。",
        invalid_following: "後続の請求日を確認してください。",
        date_out_of_range: "日付の範囲を超えています。間隔を確認してください。",
        requires_recurrence: "限定料金には繰り返し請求が必要です。",
        requires_renewal: "更新日を指定するか、期限の基準を変更してください。",
        positive_integer: "1以上の整数を入力してください。",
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
  const today = detail.summary.local_today;
  const [loadedUntil, setLoadedUntil] = useState("");
  const from = loadedUntil > today ? loadedUntil : today;
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  async function load() {
    setBusy(true);
    const until = plusDays(from, 366);
    try {
      const res = await occurrences(detail.id, from, until);
      setRows([...rows, ...res.items]);
      setLoadedUntil(until);
      setError(res.items.length ? "" : "この期間に予定はありません。");
    } catch (e) {
      setError(explain(e));
    } finally {
      setBusy(false);
    }
  }
  return (
    <div className="space-y-3">
      {buildOccurrenceDisplayGroups(contractHistoryRows(rows, today), {
        getId: (r) => r.calendar_item_id,
        getContractId: (r) => r.contract_id,
        getOccurrenceKind: (r) => r.occurrence_kind,
        getOccursAtKey: (r) => (r.time.kind === "date" ? r.time.date : r.time.utc_at),
      }).map((group) => {
        const row = group.items[0];
        return (
          <div
            className="flex flex-wrap justify-between gap-2 border-b pb-2 text-sm"
            key={row.calendar_item_id}
          >
            <span>{formatOccurrenceTime(row, detectUserTimezone(), true)}</span>
            <span>{formatOccurrenceDisplayGroupLabel(group)}</span>
          </div>
        );
      })}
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
  const { revalidate } = useRevalidator();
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
        key={editing + selected?.on}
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
      await requestJson<{ enabled: boolean }>("/contracts/" + current.id + "/recurring-notice", {
        method: "PUT",
        body: JSON.stringify({ enabled }),
      });
    } catch (e) {
      setError(explain(e));
    } finally {
      await revalidate();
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
                {record.restored_renewal && button("clear_cancellation", "自動更新の再開を記録")}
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
          {record.contract_notices_enabled === false && (
            <p>
              契約の通知がオフです。
              <Link to="/settings/notifications" className="underline">
                通知設定を開く
              </Link>
            </p>
          )}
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
                  checked={record.recurring_notice_enabled}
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
  const navigation = useNavigation();
  const { revalidate } = useRevalidator();
  const canNavigate = useRef(false);
  useLayoutEffect(() => {
    canNavigate.current = navigation.state === "idle";
    return () => {
      canNavigate.current = false;
    };
  }, [navigation.state]);
  const [id] = useState(() => old?.id ?? crypto.randomUUID());
  const future = action === "change_schedule" || action === "resume";
  const [d, setD] = useState(() => draft(old, date, future));
  const patch = (v: Partial<Draft>) => setD((prev) => ({ ...prev, ...v }));
  const [confirmedTrial, setConfirmedTrial] = useState(false);
  const [on, setOn] = useState(old?.summary.cancel_on ?? old?.summary.local_today ?? "");
  const schedule = useSchedule(old, action, selected, d, patch);
  const [keepToday, setKeepToday] = useState(true);
  const [remove, setRemove] = useState(false);
  const [preview, setPreview] = useState<Detail | null>(null);
  const remaining = useRemaining(old, action, preview);
  const [error, setError] = useState("");
  const [fieldErrors, setFieldErrors] = useState<Record<string, string>>({});
  const [server, setServer] = useState("");
  const [latest, setLatest] = useState<Detail>();
  const [pendingWrite, setPendingWrite] = useState<{ id: string; conflict: boolean }>();
  const [deleted, setDeleted] = useState(false);
  const [busy, setBusy] = useState(false);
  const locked = busy || !!pendingWrite || deleted;
  const form = useRef<HTMLFormElement>(null);
  const sequence = useRef(0);
  const today = old?.summary.local_today;
  const due = old?.summary.next_charge.kind === "scheduled" && old.summary.next_charge.on === today;
  const trialOverlap =
    d.trial &&
    d.frequency === "recurring" &&
    d.first &&
    !!d.on &&
    d.on <= d.last &&
    (d.last !== old?.terms.trial?.last_day ||
      old.terms.billing.kind !== "recurring" ||
      old.terms.billing.origin.on !== d.on ||
      old.terms.billing.origin.kind !== "first");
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
      if (remaining.editing && result.command.changes)
        Object.assign(result.command.changes, remaining.command());
      return {
        body: { ...base, command: result.command },
        warnings: result.omitted,
        errors: result.errors,
      };
    }
    const cmd: Record<string, unknown> = { kind: action, local_today: today };
    if (action === "plan") cmd.on = required(on, "on");
    if (action === "pause" && due) cmd.keep_today = keepToday;
    if (future) Object.assign(cmd, schedule.command());
    if (action === "cancel" || action === "correct_remaining")
      Object.assign(cmd, remaining.command());
    if (action === "clear_cancellation") cmd.remove_settlement = remove;
    return { body: { ...base, command: cmd }, warnings: [], errors: {} };
  }
  const validation: Record<string, string> = {};
  let key = "",
    warning = "";
  try {
    const result = payload(true);
    if (action !== "delete") key = JSON.stringify(result.body);
    Object.assign(validation, result.errors);
    warning = result.warnings.join(" ");
  } catch (e) {
    if (e instanceof FieldError) validation[e.field] = e.message;
    warning = explain(e);
  }
  useEffect(() => {
    if (locked || latest) return;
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
  }, [key, locked, latest]);
  useEffect(() => {
    if (busy) return;
    const name = Object.keys(fieldErrors)[0];
    if (!name) return;
    const field = form.current?.elements.namedItem(name);
    if (field instanceof HTMLElement) {
      const folder = field.closest("details");
      if (folder) folder.open = true;

      field.focus();
      field.scrollIntoView({ block: "center" });
    } else form.current?.querySelector<HTMLElement>("#contract-error")?.focus();
  }, [fieldErrors, busy]);
  const path = "/contracts/" + id;
  async function finish(destination: "detail" | "list") {
    // The destination loader may have read the previous version before the write committed.
    if (!canNavigate.current) return revalidate();
    setBusy(true);
    if (destination === "list") {
      await navigate("/contracts");
    } else {
      await navigate(path, { replace: true });
      close();
    }
  }
  async function checkWrite(write: { id: string; conflict: boolean }) {
    if (!canNavigate.current) return revalidate();
    setError("保存結果を確認しています。");
    let current: Detail;
    try {
      current = await getContract(id);
    } catch (e) {
      if (e instanceof ApiError && e.status === 404) {
        setPendingWrite(undefined);
        if (action === "delete") await finish("list");
        else if (old) {
          setDeleted(true);
          setError("契約が削除されたため保存できません。");
        } else setError("未登録です。入力内容を確認してもう一度保存してください。");
      } else {
        setPendingWrite(write);
        setError("保存結果がわかりません。通信が回復したら「保存結果を再確認」を押してください。");
      }
      return;
    }
    setPendingWrite(undefined);
    const result = reconcile(current, old, write.id);
    if (result === "saved") {
      await finish("detail");
    } else if (result === "retry" && !write.conflict) {
      setError("変更は保存されていません。入力内容を確認してもう一度保存してください。");
    } else {
      setLatest(current);
      setError("最新の登録内容と入力内容を比較してください。");
    }
  }
  async function save() {
    if (busy || latest || deleted) return;
    if (pendingWrite) {
      setBusy(true);
      try {
        await checkWrite(pendingWrite);
      } finally {
        setBusy(false);
      }
      return;
    }
    setError("");
    let body;
    try {
      body = payload(false).body;
    } catch (e) {
      setError(explain(e));
      if (e instanceof FieldError) {
        setFieldErrors({ [e.field]: e.message });
      }
      return;
    }
    setBusy(true);
    const writeId = crypto.randomUUID();
    try {
      if (action === "delete") {
        await requestJson(path, {
          method: "DELETE",
          headers: { "If-Match": String(old?.version) },
        });
        await finish("list");
        return;
      }
      await requestJson<Detail>(old ? path : "/contracts", {
        method: old ? "PATCH" : "POST",
        body: JSON.stringify({ ...body, write_id: writeId }),
      });
      await finish("detail");
    } catch (e) {
      if (e instanceof ApiError && e.status === 422) {
        setError(explain(e));
        const path = e.issues[0]?.path ?? "";
        const field =
          path.endsWith(".regular") && form.current?.elements.namedItem("through")
            ? "through"
            : fieldForIssue(path, d);
        setFieldErrors({ [field]: explain(e) });
      } else {
        await checkWrite({ id: writeId, conflict: e instanceof ApiError && e.status === 409 });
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
  const delta = old && preview && (edit || future) ? changeText(old, preview) : "";
  const footer =
    preview &&
    (preview.summary.state === "cancelled"
      ? remainingText(preview.summary)
      : delta || nextText(preview.summary));
  const forecast = preview ? (
    <Forecast s={preview.summary} detail={preview} preview />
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
    <FieldErrors.Provider value={{ ...validation, ...fieldErrors }}>
      <form
        ref={form}
        onInput={() => {
          setFieldErrors({});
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
              {old.title}　
              {action !== "cancel" && action !== "correct_remaining" && nextText(old.summary)}
            </p>
          )}
          <fieldset className="contents" disabled={locked}>
            {action === "edit" && old?.terms.pricing?.limited.length ? (
              <p>請求基準日や料金を訂正すると、割引を最初から計算し直します。</p>
            ) : null}
            {edit && (
              <TermsFields
                d={d}
                patch={(v) => {
                  if (
                    v.last !== undefined ||
                    v.on !== undefined ||
                    v.trial !== undefined ||
                    v.first !== undefined
                  )
                    setConfirmedTrial(false);
                  patch(v);
                }}
                existing={!!old}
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
                <input
                  type="checkbox"
                  checked={remove}
                  onChange={(e) => setRemove(e.target.checked)}
                />{" "}
                {old.cancellation.settlement.on}の精算 {money(old.cancellation.settlement.amount)}{" "}
                も削除する
              </label>
            )}
            {action === "plan" && (
              <Field type="date" name="on" label="手続き予定日" value={on} set={setOn} />
            )}
            {future && schedule.fields}
            {remaining.fields}
          </fieldset>
          {action === "delete" && <p>この契約と今後のお知らせを削除します。元に戻せません。</p>}
          {error && (
            <p tabIndex={-1} id="contract-error" role="alert" className="text-destructive">
              {error}
            </p>
          )}
          {latest && (
            <div className="rounded-xl border p-3">
              <h2>最新の登録内容（版{latest.version}）</h2>
              {old && <p>変更された項目　{changedFields(old, latest).join("、") || "版のみ"}</p>}
              <p>
                {latest.title}　{latest.notes}
              </p>
              <Forecast s={latest.summary} detail={latest} />
              <Link className="underline" to={"/contracts/" + id} reloadDocument>
                最新の契約を開く
              </Link>
            </div>
          )}
          {old && !deleted ? (
            <Button
              type="button"
              variant="ghost"
              disabled={busy}
              onClick={() => void finish("detail")}
            >
              {pendingWrite ? "契約の詳細を開く" : "変更を破棄して戻る"}
            </Button>
          ) : (
            !busy && <Link to="/contracts">一覧に戻る</Link>
          )}
        </Card>
        <aside className="space-y-4 lg:sticky lg:top-6">
          {action !== "delete" && (
            <Card className="app-panel gap-4 p-5">
              <h2 className="font-semibold">保存後の予定</h2>
              {delta && <p className="rounded-xl bg-secondary p-3 text-sm">変更箇所　{delta}</p>}
              {(warning || server) && (
                <p className="text-sm text-destructive">{warning || server}</p>
              )}
              <div aria-live="polite">{forecast}</div>
            </Card>
          )}
          <div className="fixed inset-x-0 bottom-0 z-40 flex items-center justify-between gap-2 border-t bg-background px-4 py-3 pb-[max(0.75rem,env(safe-area-inset-bottom))] shadow-lg lg:static lg:justify-end lg:rounded-2xl lg:border lg:shadow-none">
            <span className="min-w-0 text-xs break-words lg:hidden">
              {error || warning || server || footer}
            </span>
            <Button
              type="submit"
              disabled={
                busy ||
                deleted ||
                !!latest ||
                (action === "clear_cancellation" && !!old?.cancellation?.settlement && !remove)
              }
              variant={action === "delete" ? "destructive" : "default"}
            >
              {busy
                ? "確認中…"
                : pendingWrite
                  ? "保存結果を再確認"
                  : action === "delete"
                    ? "削除する"
                    : edit && (d.frequency === "unspecified" || (!d.on && d.frequency !== "once"))
                      ? "請求日未設定で保存"
                      : "保存する"}
            </Button>
          </div>
        </aside>
      </form>
    </FieldErrors.Provider>
  );
}
