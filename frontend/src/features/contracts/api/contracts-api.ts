import { redirect, type LoaderFunctionArgs } from "react-router";
import { requestJson, withQuery } from "@/shared/lib/http";
import type { CalendarItem } from "@/features/calendar";

export type Money = { amount: string; currency: string };
export type Pricing = { ongoing: Money; limited: { price: Money; cycles: number }[] };
export type Cadence = {
  kind: "days" | "weeks" | "months" | "years";
  every: number;
  day?: number | "end";
  month?: number;
};
export type Billing =
  | { kind: "unspecified" }
  | { kind: "once"; on: string }
  | {
      kind: "recurring";
      origin: { kind: "first" | "known_charge"; on: string };
      following: { first?: string; cadence: Cadence };
    };
export type Renewal =
  | { kind: "none" | "with_billing" }
  | { kind: "independent"; first: string; cadence: Cadence };
export type Terms = {
  zone: string;
  start: string | null;
  service_end: string | null;
  trial: {
    last_day: string;
    deadline: { kind: "absolute"; at: string } | { kind: "before_end"; hours: number } | null;
  } | null;
  billing: Billing;
  renewal: Renewal;
  pricing: Pricing | null;
  deadline:
    | { kind: "absolute"; at: string }
    | { kind: "before_renewal"; days: number; time: string | null; target_month: number | null }
    | null;
};
export type Regular =
  | { kind: "none" | "unknown" | "until_service_end" }
  | { kind: "through"; on: string };
export type Cancellation = {
  recorded_on: string;
  last_service_day: string | null;
  regular: Regular;
  settlement: { on: string; amount: Money | null } | null;
};
export type Charge = {
  on: string;
  source: "first" | "recurring" | "once" | "settlement";
  price: Money | null;
  related_deadline?: { basis: "trial" | "renewal"; at: string; show_from: string } | null;
  replaces_on?: string;
  notice_due?: boolean;
};
export type Summary = {
  id: string;
  title: string;
  version: number;
  as_of: string;
  local_today: string;
  zone: string;
  state: "active" | "paused" | "cancelled";
  paused_since: string | null;
  cancel_on: string | null;
  service_end: string | null;
  next_charge:
    | ({ kind: "scheduled" } & Charge)
    | { kind: "unconfirmed"; settlement: Charge | null }
    | { kind: "paused" | "unspecified" | "none" };
  next_renewal: string | null;
  next_price_change: (Charge & { cadence: Cadence }) | null;
  day_ends: string[];
  next_deadline: string | null;
  renewal_deadline: string | null;
  remaining: {
    last_regular?: Charge | null;
    count: number;
    subtotals: Money[];
    unpriced: number;
    regular_unknown: boolean;
  };
  elapsed_deadline?: string | null;
  plan_deadline?: string | null;
  plan_notice?: string | null;
  notes?: string | null;
};
export type Detail = {
  write_id?: string | null;
  last_charges?: Charge[];
  check_remaining_at?: string | null;
  id: string;
  version: number;
  title: string;
  notes: string | null;
  terms: Terms;
  summary: Summary;
  charges: Charge[];
  reference_charges: Charge[];
  cancellation: Cancellation | null;
  recurring_notice_enabled: boolean;
  contract_notices_enabled?: boolean;
  suggested_pricing: Pricing | null;
  restored_renewal: string | null;
  removed_settlement?: Cancellation["settlement"];
};
export type Collection<T> = { items: T[]; issues: { id: string | null; code: string }[] };
export type OccurrenceKind =
  | "free_trial_end"
  | "first_charge"
  | "billing"
  | "renewal"
  | "cancellation_deadline"
  | "cancellation_scheduled"
  | "service_end";
const labels = {
  free_trial_end: "無料期間終了",
  first_charge: "初回請求",
  billing: "請求",
  renewal: "更新",
  cancellation_deadline: "解約期限",
  cancellation_scheduled: "解約予定",
  service_end: "利用終了",
};
export function formatOccurrenceKindLabel(kind: OccurrenceKind) {
  return labels[kind];
}
export function money(price: Money | null) {
  if (!price) return "金額未定";
  const [integer, fraction] = price.amount.split(".");
  return (
    integer.replace(/\B(?=(\d{3})+(?!\d))/g, ",") +
    (fraction === undefined ? "" : "." + fraction) +
    (price.currency === "JPY" ? "円" : " " + price.currency)
  );
}
export async function contractsPageLoader({ request }: LoaderFunctionArgs) {
  const requestedAt = Date.now();
  const result = await requestJson<Collection<Summary>>("/contracts", { signal: request.signal });
  return { ...result, requestedAt };
}
export function getContract(id: string, signal?: AbortSignal) {
  return requestJson<Detail>("/contracts/" + id, { signal });
}
export async function contractPageLoader({ params, request }: LoaderFunctionArgs) {
  if (!params.contractId) return null;
  const requestedAt = Date.now();
  const [detail, settings] = await Promise.all([
    getContract(params.contractId, request.signal),
    requestJson<{ contract_enabled: boolean }>("/notification-preferences", {
      signal: request.signal,
    }).catch(() => null),
  ]);
  return { ...detail, requestedAt, contract_notices_enabled: settings?.contract_enabled };
}
export function contractOccurrencePageLoader({ params }: LoaderFunctionArgs) {
  return redirect("/contracts/" + params.contractId);
}
export function occurrences(id: string, from: string, until: string) {
  return requestJson<{ items: CalendarItem[] }>(
    withQuery("/contracts/" + id + "/occurrences", { from, until }),
  );
}
