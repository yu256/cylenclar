import type {
  Billing,
  Cadence,
  Detail,
  Money,
  Pricing,
  Renewal,
  Terms,
} from "../api/contracts-api";
import { detectUserTimezone } from "@/shared/lib/timezone";

export type Period = {
  kind: Cadence["kind"];
  every: string;
  day: string;
  annualDay: string;
  month: string;
};
export type Draft = {
  title: string;
  notes: string;
  zone: string;
  start: string;
  end: string;
  on: string;
  first: boolean;
  separate: boolean;
  following: string;
  cycle: Period;
  frequency: "once" | "recurring" | "unspecified";
  changedCycle: boolean;
  price: Money;
  limited: { price: Money; cycles: string }[];
  renewal: Renewal["kind"];
  renewOn: string;
  renewCycle: Period;
  trial: boolean;
  last: string;
  trialLimit: "none" | "absolute" | "before_end";
  trialHours: string;
  trialAt: string;
  limit: "none" | "absolute" | "before_renewal";
  at: string;
  days: string;
  time: string;
  target: string;
};
export function plusDays(value: string, n: number) {
  const d = new Date(value + "T00:00:00Z");
  if (!Number.isFinite(d.getTime())) return "";
  d.setUTCDate(d.getUTCDate() + n);
  return d.toISOString().slice(0, 10);
}
export function period(c?: Cadence): Period {
  return {
    kind: c?.kind ?? "months",
    every: String(c?.every ?? 1),
    day: c?.kind === "months" ? String(c.day ?? "") : "",
    annualDay: c?.kind === "years" ? String(c.day ?? "") : "",
    month: String(c?.month ?? ""),
  };
}
export function draft(detail: Detail | null, date = "", future = false): Draft {
  const t = detail?.terms,
    b = t?.billing,
    r = t?.renewal,
    d = t?.deadline,
    trial = t?.trial?.deadline;
  const rates = future ? detail?.suggested_pricing : t?.pricing;
  const recurring = b?.kind === "recurring" ? b : null;
  return {
    title: detail?.title ?? "",
    notes: detail?.notes ?? "",
    zone: t?.zone ?? detectUserTimezone(),
    start: t?.start ?? "",
    end: t?.service_end ?? "",
    on: recurring?.origin.on ?? (b?.kind === "once" ? b.on : date),
    first: recurring?.origin.kind === "first",
    separate: !!recurring?.following.first,
    following: recurring?.following.first ?? "",
    cycle: period(recurring?.following.cadence),
    frequency: b?.kind ?? "recurring",
    changedCycle: !!recurring,
    price: rates?.ongoing ?? { amount: "", currency: "JPY" },
    limited: rates?.limited.map((p) => ({ ...p, cycles: String(p.cycles) })) ?? [],
    renewal: r?.kind ?? "with_billing",
    renewOn: r?.kind === "independent" ? r.first : "",
    renewCycle: period(r?.kind === "independent" ? r.cadence : undefined),
    trial: !!t?.trial,
    last: t?.trial?.last_day ?? "",
    trialLimit: trial?.kind ?? "none",
    trialHours: trial?.kind === "before_end" ? String(trial.hours) : "6",
    trialAt: trial?.kind === "absolute" ? trial.at : "",
    limit: d?.kind ?? "none",
    at: d?.kind === "absolute" ? d.at : "",
    days: d?.kind === "before_renewal" ? String(d.days) : "1",
    time: d?.kind === "before_renewal" ? (d.time ?? "") : "18:00",
    target: d?.kind === "before_renewal" ? String(d.target_month ?? "") : "",
  };
}
export class FieldError extends Error {
  readonly field: string;
  constructor(field: string, message: string) {
    super(message);
    this.field = field;
  }
}
export function integer(value: string, field: string, min = 1, max = 4294967295) {
  const n = Number(value);
  if (!/^\d+$/.test(value) || n < min || n > max)
    throw new FieldError(
      field,
      n > max ? max + "以下の整数を入力してください" : min + "以上の整数を入力してください",
    );
  return n;
}
export function required(value: string, field: string) {
  if (!value.trim()) throw new FieldError(field, "入力してください");
  return value;
}
export function asMoney(m: Money, field: string): Money {
  const v = m.amount.trim();
  if (!v) throw new FieldError(field, "金額を入力してください");
  if (!/^-?(?:\d+|\d{1,3}(?:,\d{3})+)(?:\.\d+)?$/.test(v))
    throw new FieldError(
      field,
      v.includes(",") ? "桁区切りを確認してください（例 1,200）" : "金額を数字で入力してください",
    );
  return { ...m, amount: v.replaceAll(",", "") };
}
export function cycleForDate(cycle: Period, date: string): Period {
  if (!date) return cycle;
  const [year, month, day] = date.split("-").map(Number);
  const last = new Date(Date.UTC(year, month, 0)).getUTCDate();
  const anchor = (value: string) => (day === last && Number(value) > day ? value : "");
  return {
    ...cycle,
    day: cycle.day === "end" && day === last ? "end" : anchor(cycle.day),
    annualDay: month === 2 ? anchor(cycle.annualDay) : "",
    month: "",
  };
}

export function changeRenewalDate(cycle: Period, renewOn: string) {
  return { renewOn, renewCycle: cycleForDate(cycle, renewOn) };
}

export function cadence(p: Period, date: string, prefix: string): Cadence {
  const result: Cadence = { kind: p.kind, every: integer(p.every, prefix + ".every") };
  if (p.kind === "months" || p.kind === "years")
    result.day =
      p.kind === "months" && p.day === "end"
        ? "end"
        : integer(
            (p.kind === "years" ? p.annualDay : p.day) || date.slice(8, 10),
            prefix + ".day",
            1,
            31,
          );
  if (p.kind === "years")
    result.month = integer(p.month || date.slice(5, 7), prefix + ".month", 1, 12);
  return result;
}
export function billing(d: Draft): Billing {
  if (d.frequency === "unspecified" || (!d.on && !d.changedCycle && d.frequency === "recurring"))
    return { kind: "unspecified" };
  const on = required(d.on, "on");
  if (d.frequency === "once") return { kind: "once", on };
  const first = d.separate ? required(d.following, "following") : undefined;
  return {
    kind: "recurring",
    origin: { kind: d.first ? "first" : "known_charge", on },
    following: { ...(first ? { first } : {}), cadence: cadence(d.cycle, first ?? on, "cycle") },
  };
}
export function pricing(d: Draft): Pricing | null {
  if (!d.price.amount.trim() && !d.limited.length) return null;
  return {
    ongoing: asMoney(d.price, "price"),
    limited: d.limited.map((p, i) => ({
      price: asMoney(p.price, "price" + i),
      cycles: integer(p.cycles, "cycles" + i),
    })),
  };
}
function seconds(s: string) {
  return s.length === 16 || s.length === 5 ? s + ":00" : s;
}
// A temporary change to billing must not erase the chosen renewal schedule.
export function effectiveRenewal(frequency: Draft["frequency"], renewal: Draft["renewal"]) {
  return frequency !== "recurring" && renewal === "with_billing" ? "none" : renewal;
}

export function build(d: Draft, old: Detail | null, preview: boolean) {
  const omitted: string[] = [];
  const errors: Record<string, string> = {};
  function optional<T>(name: string, fn: () => T): T | null {
    try {
      return fn();
    } catch (e) {
      if (!preview || !(e instanceof FieldError)) throw e;
      errors[e.field] = e.message;
      omitted.push(name + "は計算に含めていません。" + e.message);
      return null;
    }
  }
  const b = billing(d);
  const renewal = effectiveRenewal(b.kind, d.renewal);
  const r: Renewal =
    renewal === "independent"
      ? {
          kind: "independent",
          first: required(d.renewOn, "renewOn"),
          cadence: cadence(d.renewCycle, d.renewOn, "renewCycle"),
        }
      : { kind: renewal };
  const t: Terms = {
    zone: d.zone,
    start: d.start || null,
    service_end: d.end || null,
    billing: b,
    renewal: r,
    pricing: optional("料金", () => pricing(d)),
    trial: d.trial
      ? {
          last_day: required(d.last, "last"),
          deadline: optional("無料期間の期限", () =>
            d.trialLimit === "absolute"
              ? { kind: "absolute" as const, at: seconds(required(d.trialAt, "trialAt")) }
              : d.trialLimit === "before_end"
                ? {
                    kind: "before_end" as const,
                    hours: integer(d.trialHours, "trialHours", 0, 8760),
                  }
                : null,
          ),
        }
      : null,
    deadline: optional("解約期限", () =>
      d.limit === "absolute"
        ? { kind: "absolute" as const, at: seconds(required(d.at, "at")) }
        : d.limit === "before_renewal"
          ? {
              kind: "before_renewal" as const,
              days: integer(d.days, "days", 0),
              time: d.time ? seconds(d.time) : null,
              target_month: d.target ? integer(d.target, "target", 1, 12) : null,
            }
          : null,
    ),
  };
  const title = preview ? d.title : required(d.title, "title");
  if (!old)
    return {
      command: { kind: "create", title, notes: d.notes || null, terms: t },
      omitted,
      errors,
    };
  const changes: Record<string, unknown> = {};
  if (title !== old.title) changes.title = title;
  if (d.notes !== (old.notes ?? "")) changes.notes = d.notes || null;
  for (const k of Object.keys(t) as (keyof Terms)[])
    if (!same(t[k], old.terms[k])) changes[k] = t[k];
  return { command: { kind: "edit", changes }, omitted, errors };
}
function same(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (!a || !b || typeof a !== "object" || typeof b !== "object") return false;
  return (
    Object.keys(a).length === Object.keys(b).length &&
    Object.entries(a).every(
      ([k, v]) => Object.hasOwn(b, k) && same(v, (b as Record<string, unknown>)[k]),
    )
  );
}

export function reconcile(current: Detail, old: Detail | null, writeId: string) {
  if (current.version === (old?.version ?? 0) + 1 && current.write_id === writeId) return "saved";
  if (
    old &&
    current.version === old.version &&
    current.summary.local_today === old.summary.local_today
  )
    return "retry";
  return "conflict";
}

export function moveFirst(d: Draft, on: string): Partial<Draft> {
  // A separate first renewal may be fixed by the provider even when the trial moves.
  const separate = d.separate && d.following !== on;
  return {
    first: true,
    frequency: "recurring",
    on,
    cycle: separate ? d.cycle : cycleForDate(d.cycle, on),
    separate,
    following: d.following > on ? d.following : "",
  };
}

export function changedFields(old: Detail, current: Detail) {
  const fields: [string, unknown, unknown][] = [
    ["サービス名", old.title, current.title],
    ["メモ", old.notes, current.notes],
    ["料金", old.terms.pricing, current.terms.pricing],
    ["請求日・周期", old.terms.billing, current.terms.billing],
    ["更新", old.terms.renewal, current.terms.renewal],
    ["無料期間", old.terms.trial, current.terms.trial],
    ["解約期限", old.terms.deadline, current.terms.deadline],
    ["解約予定", old.summary.cancel_on, current.summary.cancel_on],
    ["解約・精算", old.cancellation, current.cancellation],
    ["利用開始日", old.terms.start, current.terms.start],
    ["最終利用日", old.terms.service_end, current.terms.service_end],
    ["タイムゾーン", old.terms.zone, current.terms.zone],
    ["休止", old.summary.paused_since, current.summary.paused_since],
    ["基準日", old.summary.local_today, current.summary.local_today],
  ];
  return fields.filter(([, before, after]) => !same(before, after)).map(([name]) => name);
}

export function fieldForIssue(path: string, d: Draft) {
  const limited = /limited\[(\d+)\]/.exec(path);
  if (limited) return (path.endsWith("cycles") ? "cycles" : "price") + limited[1];
  if (path.includes("settlement")) return path.endsWith("amount") ? "amount" : "settleOn";
  if (path.endsWith(".pricing.limited")) return "frequency";
  if (path.endsWith(".renewal")) return "renewal";
  if (path.includes("pricing")) return "price";
  if (path.includes("cadence")) {
    const prefix = path.includes("renewal.cadence") ? "renewCycle" : "cycle";
    if (path.endsWith(".month")) return prefix + ".month";
    if (path.endsWith(".day") || path.endsWith(".cadence")) return prefix + ".day";
    return prefix + ".every";
  }
  if (path.endsWith("trial.last_day") || path.endsWith("last_service_day")) return "last";
  if (path.endsWith(".start")) return "start";
  if (path.includes("renewal.first")) return "renewOn";
  if (path.endsWith("following.first")) return "following";
  if (path.endsWith(".every")) return "cycle.every";
  if (path.includes("trial.deadline"))
    return d.trialLimit === "before_end" ? "trialHours" : "trialAt";
  if (path.includes("deadline")) {
    if (d.limit === "absolute") return "at";
    if (path.endsWith("target_month")) return "target";
    return path.endsWith("time") ? "time" : "days";
  }
  if (path.endsWith("service_end")) return "end";
  if (path.includes("regular")) return path.endsWith(".on") ? "through" : "regular";
  if (path.endsWith(".title")) return "title";
  return "on";
}
