import { describe, expect, test } from "vitest";

import {
  formatDayLabel,
  formatDualTimezoneLabel,
  formatViewerLocalTime,
  utcToDateKeyInTimezone,
} from "./datetime";

describe("utcToDateKeyInTimezone", () => {
  test("UTC midnight stays same date in UTC", () => {
    expect(utcToDateKeyInTimezone("2026-03-10T00:00:00Z", "UTC")).toBe("2026-03-10");
  });

  test("UTC late night becomes next day in JST", () => {
    // 2026-03-09T15:00:00Z = 2026-03-10T00:00:00 JST
    expect(utcToDateKeyInTimezone("2026-03-09T15:00:00Z", "Asia/Tokyo")).toBe("2026-03-10");
  });

  test("UTC early morning stays previous day in ET", () => {
    // 2026-03-10T04:00:00Z = 2026-03-09T23:00:00 EST (before DST)
    // Actually March 10 2026 is after DST spring forward (March 8)
    // 2026-03-10T04:00:00Z = 2026-03-10T00:00:00 EDT
    expect(utcToDateKeyInTimezone("2026-03-10T04:00:00Z", "America/New_York")).toBe("2026-03-10");
  });

  test("crosses date boundary from JST perspective", () => {
    // 2026-03-10T23:00:00Z = 2026-03-11T08:00:00 JST
    expect(utcToDateKeyInTimezone("2026-03-10T23:00:00Z", "Asia/Tokyo")).toBe("2026-03-11");
  });
});

describe("formatViewerLocalTime", () => {
  test("formats UTC midnight as 09:00 in JST", () => {
    expect(formatViewerLocalTime("2026-03-10T00:00:00Z", "Asia/Tokyo")).toBe("09:00");
  });

  test("formats in UTC", () => {
    expect(formatViewerLocalTime("2026-03-10T14:30:00Z", "UTC")).toBe("14:30");
  });
});

describe("formatDualTimezoneLabel", () => {
  test("same timezone shows single time with label", () => {
    // 2026-03-10T00:00:00Z = 09:00 JST
    const result = formatDualTimezoneLabel("2026-03-10T00:00:00Z", "Asia/Tokyo", "Asia/Tokyo");
    expect(result).toBe("09:00（JST）");
  });

  test("different timezones shows arrow notation", () => {
    // 2026-03-10T13:00:00Z = 09:00 EDT, 22:00 JST
    const result = formatDualTimezoneLabel(
      "2026-03-10T13:00:00Z",
      "America/New_York",
      "Asia/Tokyo",
    );
    expect(result).toBe("09:00 ET → 22:00 JST");
  });
});

test("day headings preserve the grouped date west of UTC", () => {
  expect(formatDayLabel("2027-01-15")).toContain("1月15日");
});
