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

export type Period = { kind: Cadence["kind"]; every: string; day: string; month: string };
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
    day: String(c?.day ?? ""),
    month: String(c?.month ?? ""),
  };
}
export function draft(detail: Detail | null, date = ""): Draft {
  const t = detail?.terms,
    b = t?.billing,
    r = t?.renewal,
    d = t?.deadline,
    trial = t?.trial?.deadline;
  const recurring = b?.kind === "recurring" ? b : null;
  return {
    title: detail?.title ?? "",
    notes: detail?.notes ?? "",
    zone: t?.zone ?? detectUserTimezone(),
    start: t?.start ?? "",
    end: t?.service_end ?? "",
    on: recurring?.origin.on ?? (b?.kind === "once" ? b.on : date),
    first: recurring?.origin.kind === "first",
    separate: !!recurring,
    following: recurring?.following.first ?? "",
    cycle: period(recurring?.following.cadence),
    frequency: b?.kind ?? "recurring",
    changedCycle: !!recurring,
    price: t?.pricing?.ongoing ?? { amount: "", currency: "JPY" },
    limited: t?.pricing?.limited.map((p) => ({ ...p, cycles: String(p.cycles) })) ?? [],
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
export function cadence(p: Period, date: string, prefix: string): Cadence {
  const result: Cadence = { kind: p.kind, every: integer(p.every, prefix + ".every") };
  if (p.kind === "months" || p.kind === "years")
    result.day =
      p.kind === "months" && p.day === "end"
        ? "end"
        : integer(p.day || date.slice(8, 10), prefix + ".day", 1, 31);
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
    following: { first, cadence: cadence(d.cycle, first ?? on, "cycle") },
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
export function build(d: Draft, old: Detail | null, preview: boolean) {
  const omitted: string[] = [];
  function optional<T>(name: string, fn: () => T): T | null {
    try {
      return fn();
    } catch (e) {
      if (!preview || !(e instanceof FieldError)) throw e;
      omitted.push(name + "は計算に含めていません。" + e.message);
      return null;
    }
  }
  const b = billing(d);
  const r: Renewal =
    d.renewal === "independent"
      ? {
          kind: "independent",
          first: required(d.renewOn, "renewOn"),
          cadence: cadence(d.renewCycle, d.renewOn, "renewCycle"),
        }
      : { kind: d.renewal === "with_billing" && b.kind === "recurring" ? "with_billing" : "none" };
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
    return { command: { kind: "create", title, notes: d.notes || null, terms: t }, omitted };
  const changes: Record<string, unknown> = {};
  if (title !== old.title) changes.title = title;
  if (d.notes !== (old.notes ?? "")) changes.notes = d.notes || null;
  for (const k of Object.keys(t) as (keyof Terms)[])
    if (!same(t[k], old.terms[k])) changes[k] = t[k];
  return { command: { kind: "edit", changes }, omitted };
}
export function same(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (!a || !b || typeof a !== "object" || typeof b !== "object") return false;
  return (
    Object.keys(a).length === Object.keys(b).length &&
    Object.entries(a).every(
      ([k, v]) => Object.hasOwn(b, k) && same(v, (b as Record<string, unknown>)[k]),
    )
  );
}
