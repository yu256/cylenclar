import { describe, expect, test } from "vitest";

import { getHoliday } from "./holidays";

describe("getHoliday", () => {
  test("returns Japanese holiday name for JP timezone", () => {
    expect(getHoliday("2026-01-01", "Asia/Tokyo")).toBe("元日");
  });

  test("returns Coming of Age Day on correct date", () => {
    expect(getHoliday("2026-01-12", "Asia/Tokyo")).toBe("成人の日");
  });

  test("returns Vernal Equinox Day (moving holiday)", () => {
    expect(getHoliday("2026-03-20", "Asia/Tokyo")).toBe("春分の日");
  });

  test("returns US holiday for America/New_York", () => {
    expect(getHoliday("2026-01-01", "America/New_York")).toBe("New Year’s Day");
  });

  test("returns US holiday for America/Los_Angeles", () => {
    expect(getHoliday("2026-07-04", "America/Los_Angeles")).toBe("Independence Day");
    expect(getHoliday("2026-07-03", "America/Los_Angeles")).toBe(
      "Independence Day (substitute day)",
    );
  });

  test("returns null for non-holiday date", () => {
    expect(getHoliday("2026-06-15", "Asia/Tokyo")).toBeNull();
  });

  test("returns null for UTC (no country)", () => {
    expect(getHoliday("2026-01-01", "UTC")).toBeNull();
  });

  test("returns null for unknown timezone", () => {
    expect(getHoliday("2026-01-01", "Pacific/Auckland")).toBeNull();
  });

  test("returns GB holiday for Europe/London", () => {
    expect(getHoliday("2026-12-25", "Europe/London")).toBe("Christmas Day");
  });

  test("returns FR holiday for Europe/Paris", () => {
    expect(getHoliday("2026-07-14", "Europe/Paris")).toBe("Fête Nationale de la France");
  });

  test("includes Hari Raya Haji when it ends before local midnight", () => {
    expect(getHoliday("2026-05-27", "Asia/Singapore")).toBe("Hari Raya Haji");
    expect(getHoliday("2026-05-28", "Asia/Singapore")).toBeNull();
  });

  test("includes the middle and last days of a multi-day holiday in local time", () => {
    expect(getHoliday("2026-02-17", "Asia/Seoul")).toBe("설날");
    expect(getHoliday("2026-02-18", "Asia/Seoul")).toBe("설날");
    expect(getHoliday("2026-02-19", "Asia/Seoul")).toBeNull();
  });

  test("returns KR holiday for Asia/Seoul", () => {
    expect(getHoliday("2026-03-01", "Asia/Seoul")).toBe("3·1절");
  });
});
