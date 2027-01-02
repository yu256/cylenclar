import type {
  ContractBillingAnchorKind,
  ContractBillingCadence,
  ContractOverview,
  ContractPayload,
  ContractState,
  Money,
  RecurrenceUnit,
} from "../api/contracts-api";
import {
  optionalApiLocalDate,
  optionalApiLocalDateTime,
  toInputDateTimeValue,
  toInputDateValue,
} from "@/shared/lib/datetime";

function parsePositiveInt(value: string): number | null {
  const n = Number.parseInt(value, 10);
  return Number.isNaN(n) || n < 0 ? null : n;
}

export function validCycleCount(value: string) {
  return /^\d+$/.test(value) && Number(value) > 0 && Number(value) <= 0xffff_ffff;
}

export type AutomationMode = "auto" | "manual";
export type BillingCadenceValue = ContractBillingCadence | "none";
export type CancellationDeadlineMode = "absolute" | "trial_end" | "renewal";

export type ContractFormState = {
  title: string;
  notes: string;
  state: ContractState;
  ongoing: Money;
  limited: (Money & { cycles: string })[];
  timezone_id: string;
  service_start_at: string;
  free_trial_end_at: string;
  first_charge_at: string;
  automation_mode: AutomationMode;
  billing_cadence: BillingCadenceValue;
  billing_anchor_kind: ContractBillingAnchorKind;
  billing_every: string;
  billing_unit: RecurrenceUnit;
  renewal_every: string;
  renewal_unit: RecurrenceUnit;
  cancellation_deadline_mode: CancellationDeadlineMode;
  cancellation_deadline_at: string;
  cancellation_deadline_hours_before: string;
  cancellation_deadline_target_month: number | null;
  cancellation_scheduled_at: string;
  service_end_at: string;
};

export function createContractFormState(
  contract: ContractOverview | null,
  fallbackTimezone: string,
  defaultDate?: string | null,
): ContractFormState {
  const scheduleConfig = contract?.terms.schedule_config;
  const autoSchedule = scheduleConfig?.mode === "auto" ? scheduleConfig.auto_schedule : undefined;
  const automationMode = scheduleConfig?.mode === "manual" ? "manual" : "auto";
  const billingCadence =
    scheduleConfig?.mode === "none" ? "none" : (autoSchedule?.cadence ?? "monthly");

  return {
    title: contract?.contract.title ?? "",
    notes: contract?.contract.notes ?? "",
    state: contract?.contract.state ?? "active",
    ongoing: contract?.contract.pricing_schedule?.ongoing ?? { amount: "", currency: "JPY" },
    limited:
      contract?.contract.pricing_schedule?.limited.map(({ price, cycles }) => ({
        ...price,
        cycles: String(cycles),
      })) ?? [],
    timezone_id: contract?.terms.timezone_id ?? fallbackTimezone,
    service_start_at: toInputDateValue(contract?.terms.service_start_at) || defaultDate || "",
    free_trial_end_at: toInputDateValue(contract?.terms.free_trial_end_at) || "",
    first_charge_at: toInputDateValue(contract?.terms.first_charge_at) || "",
    automation_mode: contract ? automationMode : "auto",
    billing_cadence: contract ? billingCadence : "monthly",
    billing_anchor_kind: autoSchedule?.anchor_kind ?? "charge_day",
    billing_every: contract?.terms.billing_rule ? String(contract.terms.billing_rule.every) : "",
    billing_unit: contract?.terms.billing_rule?.unit ?? "months",
    renewal_every: contract?.terms.renewal_rule ? String(contract.terms.renewal_rule.every) : "",
    renewal_unit: contract?.terms.renewal_rule?.unit ?? "years",
    cancellation_deadline_mode:
      contract?.terms.cancellation_deadline_anchor === "trial_end"
        ? "trial_end"
        : contract?.terms.cancellation_deadline_hours_before != null
          ? "renewal"
          : "absolute",
    cancellation_deadline_at: toInputDateTimeValue(contract?.terms.cancellation_deadline_at) || "",
    cancellation_deadline_hours_before:
      contract?.terms.cancellation_deadline_hours_before != null
        ? String(contract.terms.cancellation_deadline_hours_before)
        : "",
    cancellation_deadline_target_month: contract?.terms.cancellation_deadline_target_month ?? null,
    cancellation_scheduled_at: toInputDateValue(contract?.terms.cancellation_scheduled_at) || "",
    service_end_at: toInputDateValue(contract?.terms.service_end_at) || "",
  };
}

export function buildContractPayload(state: ContractFormState): ContractPayload {
  const serviceStartAt = optionalApiLocalDate(state.service_start_at);
  if (!serviceStartAt) {
    throw new Error("利用開始日を入力してください。");
  }

  const firstChargeAt = optionalApiLocalDate(state.first_charge_at);
  const billingEvery = Number.parseInt(state.billing_every, 10);
  const renewalEvery = Number.parseInt(state.renewal_every, 10);
  const autoSchedule =
    state.automation_mode === "auto" && state.billing_cadence !== "none"
      ? {
          cadence: state.billing_cadence,
          anchor_kind:
            state.billing_cadence === "yearly" ? "charge_day" : state.billing_anchor_kind,
        }
      : undefined;

  const amount = state.ongoing.amount.trim();
  if (!amount && state.limited.length) {
    throw new Error("期間限定料金の終了後に適用する通常料金を入力してください。");
  }
  const limited = state.limited.map((phase, index) => {
    const amount = phase.amount.trim();
    if (!amount) throw new Error(`期間限定料金${index + 1}の金額を入力してください。`);
    if (!validCycleCount(phase.cycles)) {
      throw new Error(`期間限定料金${index + 1}の回数は1以上の整数で入力してください。`);
    }
    return { price: { amount, currency: phase.currency }, cycles: Number(phase.cycles) };
  });

  return {
    title: state.title.trim(),
    notes: state.notes.trim() || undefined,
    state: state.state,
    pricing_schedule: amount
      ? { limited, ongoing: { amount, currency: state.ongoing.currency } }
      : null,
    terms: {
      timezone_id: state.timezone_id,
      service_start_at: serviceStartAt,
      free_trial_end_at: optionalApiLocalDate(state.free_trial_end_at),
      first_charge_at: firstChargeAt,
      auto_schedule: autoSchedule,
      billing_rule:
        state.automation_mode === "manual" && state.billing_every && firstChargeAt
          ? {
              every: billingEvery,
              unit: state.billing_unit,
              anchor_at: firstChargeAt,
            }
          : undefined,
      renewal_rule:
        state.automation_mode === "manual" && state.renewal_every
          ? {
              every: renewalEvery,
              unit: state.renewal_unit,
              anchor_at: serviceStartAt,
            }
          : undefined,
      cancellation_deadline_at:
        state.cancellation_deadline_mode === "absolute"
          ? optionalApiLocalDateTime(state.cancellation_deadline_at)
          : undefined,
      cancellation_deadline_hours_before:
        state.cancellation_deadline_mode === "trial_end" ||
        state.cancellation_deadline_mode === "renewal"
          ? (parsePositiveInt(state.cancellation_deadline_hours_before) ?? undefined)
          : undefined,
      cancellation_deadline_anchor:
        state.cancellation_deadline_mode === "trial_end" ||
        state.cancellation_deadline_mode === "renewal"
          ? state.cancellation_deadline_mode
          : undefined,
      cancellation_deadline_target_month:
        state.cancellation_deadline_mode === "renewal" &&
        state.cancellation_deadline_target_month != null
          ? state.cancellation_deadline_target_month
          : undefined,
      cancellation_scheduled_at: optionalApiLocalDate(state.cancellation_scheduled_at),
      service_end_at: optionalApiLocalDate(state.service_end_at),
    },
  };
}
