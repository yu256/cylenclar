import { describe, expect, it } from "vitest";

import type { ContractOverview } from "../api/contracts-api";
import {
  buildContractPayload,
  createContractFormState,
  type ContractFormState,
} from "./contract-form";

function baseContractOverview(): ContractOverview {
  return {
    contract: {
      id: "cnt_1",
      title: "Streaming",
      notes: null,
      state: "active",
      pricing_schedule: [{ amount: "1200", currency: "JPY", duration: { type: "ongoing" } }],
    },
    terms: {
      timezone_id: "Asia/Tokyo",
      schedule_config: { mode: "none" },
      service_start_at: "2026-01-10",
      free_trial_end_at: null,
      first_charge_at: "2026-01-10",
      billing_rule: null,
      renewal_rule: null,
      cancellation_deadline_at: null,
      cancellation_deadline_hours_before: null,
      cancellation_deadline_target_month: null,
      cancellation_deadline_anchor: null,
      cancellation_scheduled_at: null,
      service_end_at: null,
    },
    occurrences: [],
  };
}

function baseFormState(): ContractFormState {
  return {
    title: "Streaming",
    notes: "",
    state: "active",
    pricing_phases: [{ amount: "1200", currency: "JPY", duration_type: "ongoing", cycles: "" }],
    timezone_id: "Asia/Tokyo",
    service_start_at: "2026-01-10",
    free_trial_end_at: "",
    first_charge_at: "",
    automation_mode: "auto",
    billing_cadence: "monthly",
    billing_anchor_kind: "month_end",
    billing_every: "",
    billing_unit: "months",
    renewal_every: "",
    renewal_unit: "years",
    cancellation_deadline_mode: "absolute",
    cancellation_deadline_at: "",
    cancellation_deadline_hours_before: "",
    cancellation_deadline_target_month: null,
    cancellation_scheduled_at: "",
    service_end_at: "",
  };
}

describe("createContractFormState", () => {
  it("uses backend auto schedule metadata for monthly schedules", () => {
    const contract: ContractOverview = {
      ...baseContractOverview(),
      terms: {
        ...baseContractOverview().terms,
        schedule_config: {
          mode: "auto",
          auto_schedule: {
            cadence: "monthly",
            anchor_kind: "month_end",
          },
        },
      },
    };

    const actual = createContractFormState(contract, "UTC");

    expect(actual.automation_mode).toBe("auto");
    expect(actual.billing_cadence).toBe("monthly");
    expect(actual.billing_anchor_kind).toBe("month_end");
  });

  it("uses backend auto schedule metadata for yearly schedules", () => {
    const contract: ContractOverview = {
      ...baseContractOverview(),
      terms: {
        ...baseContractOverview().terms,
        schedule_config: {
          mode: "auto",
          auto_schedule: {
            cadence: "yearly",
            anchor_kind: "charge_day",
          },
        },
      },
    };

    const actual = createContractFormState(contract, "UTC");

    expect(actual.automation_mode).toBe("auto");
    expect(actual.billing_cadence).toBe("yearly");
    expect(actual.billing_anchor_kind).toBe("charge_day");
  });

  it("uses backend none schedule metadata for one-off contracts", () => {
    const actual = createContractFormState(baseContractOverview(), "UTC");

    expect(actual.automation_mode).toBe("auto");
    expect(actual.billing_cadence).toBe("none");
    expect(actual.billing_anchor_kind).toBe("charge_day");
  });

  it("uses backend manual schedule metadata without inferring auto mode", () => {
    const contract: ContractOverview = {
      ...baseContractOverview(),
      terms: {
        ...baseContractOverview().terms,
        schedule_config: { mode: "manual" },
        billing_rule: {
          every: 2,
          unit: "months",
          anchor_at: "2026-01-10",
          anchor_kind: "exact_day",
        },
      },
    };

    const actual = createContractFormState(contract, "UTC");

    expect(actual.automation_mode).toBe("manual");
    expect(actual.billing_cadence).toBe("monthly");
  });

  it("detects renewal mode from cancellation_deadline_hours_before without anchor", () => {
    const contract: ContractOverview = {
      ...baseContractOverview(),
      terms: {
        ...baseContractOverview().terms,
        cancellation_deadline_hours_before: 48,
      },
    };

    const actual = createContractFormState(contract, "UTC");

    expect(actual.cancellation_deadline_mode).toBe("renewal");
    expect(actual.cancellation_deadline_hours_before).toBe("48");
  });

  it("defaults to absolute mode when no offset is present", () => {
    const actual = createContractFormState(baseContractOverview(), "UTC");

    expect(actual.cancellation_deadline_mode).toBe("absolute");
    expect(actual.cancellation_deadline_hours_before).toBe("");
  });

  it("restores target_month from server value", () => {
    const contract: ContractOverview = {
      ...baseContractOverview(),
      terms: {
        ...baseContractOverview().terms,
        cancellation_deadline_hours_before: 48,
        cancellation_deadline_target_month: 12,
      },
    };

    const actual = createContractFormState(contract, "UTC");

    expect(actual.cancellation_deadline_target_month).toBe(12);
  });

  it("defaults target_month to null when not set", () => {
    const actual = createContractFormState(baseContractOverview(), "UTC");

    expect(actual.cancellation_deadline_target_month).toBeNull();
  });
});

describe("buildContractPayload", () => {
  it("builds auto schedule payload without manual recurrence rules", () => {
    const actual = buildContractPayload(baseFormState());

    expect(actual.terms.auto_schedule).toEqual({
      cadence: "monthly",
      anchor_kind: "month_end",
    });
    expect(actual.terms.billing_rule).toBeUndefined();
    expect(actual.terms.renewal_rule).toBeUndefined();
    expect(actual.terms.service_start_at).toBe("2026-01-10");
  });

  it("builds yearly auto schedule payload with a charge-day anchor", () => {
    const actual = buildContractPayload({
      ...baseFormState(),
      billing_cadence: "yearly",
      billing_anchor_kind: "month_end",
    });

    expect(actual.terms.auto_schedule).toEqual({
      cadence: "yearly",
      anchor_kind: "charge_day",
    });
  });

  it("omits schedule rules when auto mode is set to none", () => {
    const actual = buildContractPayload({
      ...baseFormState(),
      billing_cadence: "none",
      first_charge_at: "2026-01-10",
    });

    expect(actual.terms.auto_schedule).toBeUndefined();
    expect(actual.terms.billing_rule).toBeUndefined();
    expect(actual.terms.renewal_rule).toBeUndefined();
  });

  it("builds manual recurrence payload without auto schedule", () => {
    const actual = buildContractPayload({
      ...baseFormState(),
      automation_mode: "manual",
      first_charge_at: "2026-01-15",
      billing_every: "1",
      billing_unit: "months",
      renewal_every: "1",
      renewal_unit: "years",
    });

    expect(actual.terms.auto_schedule).toBeUndefined();
    expect(actual.terms.billing_rule).toEqual({
      every: 1,
      unit: "months",
      anchor_at: "2026-01-15",
    });
    expect(actual.terms.renewal_rule).toEqual({
      every: 1,
      unit: "years",
      anchor_at: "2026-01-10",
    });
  });

  it("sends cancellation_deadline_hours_before in renewal mode", () => {
    const actual = buildContractPayload({
      ...baseFormState(),
      cancellation_deadline_mode: "renewal",
      cancellation_deadline_hours_before: "48",
    });

    expect(actual.terms.cancellation_deadline_hours_before).toBe(48);
    expect(actual.terms.cancellation_deadline_at).toBeUndefined();
  });

  it("sends cancellation_deadline_at in absolute mode", () => {
    const actual = buildContractPayload({
      ...baseFormState(),
      cancellation_deadline_mode: "absolute",
      cancellation_deadline_at: "2026-06-01T09:00",
    });

    expect(actual.terms.cancellation_deadline_at).toBe("2026-06-01T09:00:00");
    expect(actual.terms.cancellation_deadline_hours_before).toBeUndefined();
  });

  it("omits both deadline fields when renewal mode has empty value", () => {
    const actual = buildContractPayload({
      ...baseFormState(),
      cancellation_deadline_mode: "renewal",
      cancellation_deadline_hours_before: "",
    });

    expect(actual.terms.cancellation_deadline_hours_before).toBeUndefined();
    expect(actual.terms.cancellation_deadline_at).toBeUndefined();
  });

  it("omits deadline hours when offset value is non-numeric", () => {
    const actual = buildContractPayload({
      ...baseFormState(),
      cancellation_deadline_mode: "renewal",
      cancellation_deadline_hours_before: "abc",
    });

    expect(actual.terms.cancellation_deadline_hours_before).toBeUndefined();
  });

  it("accepts zero offset as end-of-renewal-day deadline", () => {
    const actual = buildContractPayload({
      ...baseFormState(),
      cancellation_deadline_mode: "renewal",
      cancellation_deadline_hours_before: "0",
    });

    expect(actual.terms.cancellation_deadline_hours_before).toBe(0);
  });

  it("sends target_month in renewal mode when set", () => {
    const actual = buildContractPayload({
      ...baseFormState(),
      cancellation_deadline_mode: "renewal",
      cancellation_deadline_hours_before: "48",
      cancellation_deadline_target_month: 12,
    });

    expect(actual.terms.cancellation_deadline_target_month).toBe(12);
  });

  it("omits target_month in absolute mode", () => {
    const actual = buildContractPayload({
      ...baseFormState(),
      cancellation_deadline_mode: "absolute",
      cancellation_deadline_target_month: 12,
    });

    expect(actual.terms.cancellation_deadline_target_month).toBeUndefined();
  });

  it("omits target_month when null", () => {
    const actual = buildContractPayload({
      ...baseFormState(),
      cancellation_deadline_mode: "renewal",
      cancellation_deadline_hours_before: "48",
      cancellation_deadline_target_month: null,
    });

    expect(actual.terms.cancellation_deadline_target_month).toBeUndefined();
  });

  it("sends anchor trial_end in payload", () => {
    const actual = buildContractPayload({
      ...baseFormState(),
      cancellation_deadline_mode: "trial_end",
      cancellation_deadline_hours_before: "6",
    });

    expect(actual.terms.cancellation_deadline_anchor).toBe("trial_end");
    expect(actual.terms.cancellation_deadline_hours_before).toBe(6);
    expect(actual.terms.cancellation_deadline_at).toBeUndefined();
    expect(actual.terms.cancellation_deadline_target_month).toBeUndefined();
  });

  it("sends anchor renewal in payload", () => {
    const actual = buildContractPayload({
      ...baseFormState(),
      cancellation_deadline_mode: "renewal",
      cancellation_deadline_hours_before: "48",
    });

    expect(actual.terms.cancellation_deadline_anchor).toBe("renewal");
    expect(actual.terms.cancellation_deadline_hours_before).toBe(48);
  });

  it("omits anchor in absolute mode", () => {
    const actual = buildContractPayload({
      ...baseFormState(),
      cancellation_deadline_mode: "absolute",
      cancellation_deadline_at: "2026-06-01T09:00",
    });

    expect(actual.terms.cancellation_deadline_anchor).toBeUndefined();
  });

  it("omits target_month in trial_end mode", () => {
    const actual = buildContractPayload({
      ...baseFormState(),
      cancellation_deadline_mode: "trial_end",
      cancellation_deadline_hours_before: "6",
      cancellation_deadline_target_month: 12,
    });

    expect(actual.terms.cancellation_deadline_target_month).toBeUndefined();
  });
});

describe("createContractFormState — defaultDate", () => {
  it("uses defaultDate as service_start_at for new contract", () => {
    const actual = createContractFormState(null, "UTC", "2026-04-15");

    expect(actual.service_start_at).toBe("2026-04-15");
  });

  it("ignores defaultDate when contract already has service_start_at", () => {
    const actual = createContractFormState(baseContractOverview(), "UTC", "2026-04-15");

    expect(actual.service_start_at).toBe("2026-01-10");
  });

  it("falls back to empty string when defaultDate is null", () => {
    const actual = createContractFormState(null, "UTC", null);

    expect(actual.service_start_at).toBe("");
  });

  it("falls back to empty string when defaultDate is omitted", () => {
    const actual = createContractFormState(null, "UTC");

    expect(actual.service_start_at).toBe("");
  });
});

describe("createContractFormState — multi-phase pricing", () => {
  it("maps multi-phase pricing_schedule to form state", () => {
    const contract: ContractOverview = {
      ...baseContractOverview(),
      contract: {
        ...baseContractOverview().contract,
        pricing_schedule: [
          { amount: "500", currency: "JPY", duration: { type: "limited", cycles: 3 } },
          { amount: "1200", currency: "JPY", duration: { type: "ongoing" } },
        ],
      },
    };

    const actual = createContractFormState(contract, "UTC");

    expect(actual.pricing_phases).toEqual([
      { amount: "500", currency: "JPY", duration_type: "limited", cycles: "3" },
      { amount: "1200", currency: "JPY", duration_type: "ongoing", cycles: "" },
    ]);
  });

  it("defaults to single ongoing phase for new contract", () => {
    const actual = createContractFormState(null, "UTC");

    expect(actual.pricing_phases).toEqual([
      { amount: "", currency: "JPY", duration_type: "ongoing", cycles: "" },
    ]);
  });
});

describe("buildContractPayload — multi-phase pricing", () => {
  it("builds multi-phase pricing_schedule from form state", () => {
    const actual = buildContractPayload({
      ...baseFormState(),
      pricing_phases: [
        { amount: "500", currency: "JPY", duration_type: "limited", cycles: "3" },
        { amount: "1200", currency: "JPY", duration_type: "ongoing", cycles: "" },
      ],
    });

    expect(actual.pricing_schedule).toEqual([
      { amount: "500", currency: "JPY", duration: { type: "limited", cycles: 3 } },
      { amount: "1200", currency: "JPY", duration: { type: "ongoing" } },
    ]);
  });

  it.each([
    ["empty cycles", ""],
    ["zero cycles", "0"],
    ["non numeric cycles", "abc"],
  ])("rejects limited phase with %s", (_label, cycles) => {
    expect(() =>
      buildContractPayload({
        ...baseFormState(),
        pricing_phases: [
          { amount: "500", currency: "JPY", duration_type: "limited", cycles },
          { amount: "1200", currency: "JPY", duration_type: "ongoing", cycles: "" },
        ],
      }),
    ).toThrow("料金フェーズ1の回数は1以上の整数で入力してください。");
  });

  it("filters out phases with empty amounts", () => {
    const actual = buildContractPayload({
      ...baseFormState(),
      pricing_phases: [
        { amount: "", currency: "JPY", duration_type: "limited", cycles: "3" },
        { amount: "1200", currency: "JPY", duration_type: "ongoing", cycles: "" },
      ],
    });

    expect(actual.pricing_schedule).toEqual([
      { amount: "1200", currency: "JPY", duration: { type: "ongoing" } },
    ]);
  });

  it("returns undefined pricing_schedule when all phases empty", () => {
    const actual = buildContractPayload({
      ...baseFormState(),
      pricing_phases: [{ amount: "", currency: "JPY", duration_type: "ongoing", cycles: "" }],
    });

    expect(actual.pricing_schedule).toBeUndefined();
  });
});

describe("createContractFormState — anchor detection", () => {
  it("detects trial_end mode from anchor", () => {
    const contract: ContractOverview = {
      ...baseContractOverview(),
      terms: {
        ...baseContractOverview().terms,
        cancellation_deadline_hours_before: 6,
        cancellation_deadline_anchor: "trial_end",
      },
    };

    const actual = createContractFormState(contract, "UTC");

    expect(actual.cancellation_deadline_mode).toBe("trial_end");
    expect(actual.cancellation_deadline_hours_before).toBe("6");
  });

  it("detects renewal mode from hours and anchor", () => {
    const contract: ContractOverview = {
      ...baseContractOverview(),
      terms: {
        ...baseContractOverview().terms,
        cancellation_deadline_hours_before: 48,
        cancellation_deadline_anchor: "renewal",
      },
    };

    const actual = createContractFormState(contract, "UTC");

    expect(actual.cancellation_deadline_mode).toBe("renewal");
    expect(actual.cancellation_deadline_hours_before).toBe("48");
  });
});
