import type { LoaderFunctionArgs } from "react-router";

import { requestJson } from "@/shared/lib/http";

export type ContractState = "trial" | "active" | "cancellation_scheduled" | "cancelled" | "paused";

export type RecurrenceUnit = "days" | "weeks" | "months" | "years";
export type RecurrenceAnchorKind = "exact_day" | "month_start" | "month_end";
export type ContractBillingCadence = "monthly" | "yearly";
export type ContractBillingAnchorKind = "charge_day" | "month_start" | "month_end";

export type OccurrenceKind =
  | "free_trial_end"
  | "first_charge"
  | "billing"
  | "renewal"
  | "cancellation_deadline"
  | "cancellation_scheduled"
  | "service_end";

export type OccurrenceActionState =
  | "pending"
  | "completed"
  | "paid"
  | "renewed"
  | "cancellation_done";

export type RecurrenceRule = {
  every: number;
  unit: RecurrenceUnit;
  anchor_at: string;
  anchor_kind?: RecurrenceAnchorKind;
};

export type ContractAutoSchedule = {
  cadence: ContractBillingCadence;
  anchor_kind: ContractBillingAnchorKind;
};

export type ContractScheduleConfig =
  | { mode: "none" }
  | { mode: "manual" }
  | { mode: "auto"; auto_schedule: ContractAutoSchedule };

export type ContractOccurrence = {
  id: string;
  contract_id: string;
  occurrence_kind: OccurrenceKind;
  occurs_local_at: string;
  timezone_id: string;
  action_state: OccurrenceActionState;
  notification_minutes_before?: number | null;
  amount_snapshot?: string | null;
  currency_snapshot?: string | null;
  terms_version?: number;
};

export type PhaseDuration = { type: "limited"; cycles: number } | { type: "ongoing" };
export type PricingPhase = { amount: string; currency: string; duration: PhaseDuration };

export type ContractOverview = {
  contract: {
    id: string;
    title: string;
    notes: string | null;
    state: ContractState;
    pricing_schedule: PricingPhase[] | null;
  };
  terms: {
    timezone_id: string;
    schedule_config: ContractScheduleConfig;
    service_start_at: string;
    free_trial_end_at: string | null;
    first_charge_at: string | null;
    billing_rule: RecurrenceRule | null;
    renewal_rule: RecurrenceRule | null;
    cancellation_deadline_at: string | null;
    cancellation_deadline_hours_before: number | null;
    cancellation_deadline_target_month: number | null;
    cancellation_deadline_anchor: "trial_end" | "renewal" | null;
    cancellation_scheduled_at: string | null;
    service_end_at: string | null;
  };
  occurrences: ContractOccurrence[];
};

export type ContractOccurrenceDetail = {
  contract: ContractOverview["contract"];
  occurrence: ContractOccurrence;
};

export type ContractPayload = {
  title: string;
  notes?: string;
  state: ContractState;
  pricing_schedule?: PricingPhase[];
  terms: {
    timezone_id: string;
    service_start_at: string;
    free_trial_end_at?: string;
    first_charge_at?: string;
    auto_schedule?: ContractAutoSchedule;
    billing_rule?: RecurrenceRule;
    renewal_rule?: RecurrenceRule;
    cancellation_deadline_at?: string;
    cancellation_deadline_hours_before?: number;
    cancellation_deadline_target_month?: number;
    cancellation_deadline_anchor?: "trial_end" | "renewal";
    cancellation_scheduled_at?: string;
    service_end_at?: string;
  };
};

export const contractStateOptions = [
  { value: "active", label: "利用中" },
  { value: "trial", label: "無料期間" },
  { value: "cancellation_scheduled", label: "解約予定" },
  { value: "paused", label: "停止中" },
  { value: "cancelled", label: "解約済み" },
] as const satisfies Array<{ value: ContractState; label: string }>;

export const recurrenceUnitOptions: Array<{ value: RecurrenceUnit; label: string }> = [
  { value: "days", label: "日ごと" },
  { value: "weeks", label: "週ごと" },
  { value: "months", label: "か月ごと" },
  { value: "years", label: "年ごと" },
];

export const billingCadenceOptions: Array<{
  value: ContractBillingCadence | "none";
  label: string;
}> = [
  { value: "none", label: "繰り返しなし" },
  { value: "monthly", label: "月払い" },
  { value: "yearly", label: "年払い" },
];

export const billingAnchorOptions: Array<{
  value: ContractBillingAnchorKind;
  label: string;
}> = [
  { value: "charge_day", label: "初回請求日と同じ日付" },
  { value: "month_start", label: "毎月1日" },
  { value: "month_end", label: "毎月末日" },
];

export function formatContractStateLabel(state: ContractState) {
  return contractStateOptions.find((option) => option.value === state)?.label ?? state;
}

export function formatOccurrenceKindLabel(kind: OccurrenceKind) {
  switch (kind) {
    case "free_trial_end":
      return "無料期間終了";
    case "first_charge":
      return "初回請求";
    case "billing":
      return "請求日";
    case "renewal":
      return "更新日";
    case "cancellation_deadline":
      return "解約期限";
    case "cancellation_scheduled":
      return "解約予定日";
    case "service_end":
      return "利用終了日";
  }
}

export function formatOccurrenceActionStateLabel(actionState: OccurrenceActionState) {
  switch (actionState) {
    case "pending":
      return "未対応";
    case "completed":
      return "完了";
    case "paid":
      return "支払い済み";
    case "renewed":
      return "更新済み";
    case "cancellation_done":
      return "解約完了";
  }
}

export async function contractsPageLoader({ request }: LoaderFunctionArgs) {
  return requestJson<ContractOverview[]>("/contracts", {
    signal: request.signal,
  });
}

export async function contractPageLoader({
  params,
  request,
}: LoaderFunctionArgs): Promise<ContractOverview | null> {
  if (!params.contractId) {
    return null;
  }

  return requestJson<ContractOverview>(`/contracts/${params.contractId}`, {
    signal: request.signal,
  });
}

export async function contractOccurrencePageLoader({
  params,
  request,
}: LoaderFunctionArgs): Promise<ContractOccurrenceDetail> {
  return requestJson<ContractOccurrenceDetail>(
    `/contracts/${params.contractId}/occurrences/${params.occurrenceId}`,
    {
      signal: request.signal,
    },
  );
}

export async function saveContract(contractId: string | null, payload: ContractPayload) {
  return requestJson<ContractOverview>(contractId ? `/contracts/${contractId}` : "/contracts", {
    method: contractId ? "PATCH" : "POST",
    body: JSON.stringify(payload),
  });
}

export async function deleteContract(contractId: string) {
  return requestJson<{ ok: boolean }>(`/contracts/${contractId}`, {
    method: "DELETE",
  });
}

export async function updateOccurrenceActionState(
  contractId: string,
  occurrenceId: string,
  actionState: OccurrenceActionState,
) {
  return requestJson<ContractOccurrenceDetail>(
    `/contracts/${contractId}/occurrences/${occurrenceId}/action-state`,
    {
      method: "PATCH",
      body: JSON.stringify({ action_state: actionState }),
    },
  );
}
