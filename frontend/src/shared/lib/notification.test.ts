import { describe, expect, test } from "vitest";

import { formatNotificationMinutesLabel, isPresetValue } from "@/shared/lib/notification";

describe("isPresetValue", () => {
  test("null is a preset (no notification)", () => {
    expect(isPresetValue(null)).toBe(true);
  });

  test("0 is a preset (at event time)", () => {
    expect(isPresetValue(0)).toBe(true);
  });

  test("values not in the preset list are rejected", () => {
    expect(isPresetValue(15)).toBe(false);
    expect(isPresetValue(90)).toBe(false);
  });
});

describe("formatNotificationMinutesLabel", () => {
  test("null and undefined both mean no notification", () => {
    expect(formatNotificationMinutesLabel(null)).toBe("通知しない");
    expect(formatNotificationMinutesLabel(undefined)).toBe("通知しない");
  });

  test("0 means at event time, not 0分前", () => {
    expect(formatNotificationMinutesLabel(0)).toBe("予定時刻");
  });

  test("preset value returns its label rather than raw minutes", () => {
    // 60 minutes is a preset labelled "1時間前"
    expect(formatNotificationMinutesLabel(60)).toBe("1時間前");
  });

  test("non-preset value falls back to N分前", () => {
    // 61 is not a preset — should not get the "1時間前" label
    expect(formatNotificationMinutesLabel(61)).toBe("61分前");
  });

  test("preset boundary: 59 is custom, 60 is preset", () => {
    expect(formatNotificationMinutesLabel(59)).toBe("59分前");
    expect(formatNotificationMinutesLabel(60)).toBe("1時間前");
  });
});
