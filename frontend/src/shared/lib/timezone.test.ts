import { describe, expect, test } from "vitest";

import { timezoneToCountry } from "./timezone";

describe("timezoneToCountry", () => {
  test("Asia/Tokyo maps to JP", () => {
    expect(timezoneToCountry("Asia/Tokyo")).toBe("JP");
  });

  test("Asia/Seoul maps to KR", () => {
    expect(timezoneToCountry("Asia/Seoul")).toBe("KR");
  });

  test("Asia/Singapore maps to SG", () => {
    expect(timezoneToCountry("Asia/Singapore")).toBe("SG");
  });

  test("Europe/London maps to GB", () => {
    expect(timezoneToCountry("Europe/London")).toBe("GB");
  });

  test("Europe/Paris maps to FR", () => {
    expect(timezoneToCountry("Europe/Paris")).toBe("FR");
  });

  test("all US timezones map to US", () => {
    expect(timezoneToCountry("America/Los_Angeles")).toBe("US");
    expect(timezoneToCountry("America/Denver")).toBe("US");
    expect(timezoneToCountry("America/Chicago")).toBe("US");
    expect(timezoneToCountry("America/New_York")).toBe("US");
  });

  test("UTC maps to null", () => {
    expect(timezoneToCountry("UTC")).toBeNull();
  });

  test("unknown timezone maps to null", () => {
    expect(timezoneToCountry("Pacific/Auckland")).toBeNull();
  });
});
