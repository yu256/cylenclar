import { describe, expect, test } from "vitest";

import { buildPendingItemsQuery } from "./pending-items-api";

describe("buildPendingItemsQuery", () => {
  test.each([
    {
      name: "builds a bounded 7-day query",
      input: { days: "7", status: "pending" } as const,
      expected: {
        status: "pending",
        days_behind: 7,
        days_ahead: 7,
      },
    },
    {
      name: "builds a bounded 30-day query",
      input: { days: "30", status: "all" } as const,
      expected: {
        status: "all",
        days_behind: 30,
        days_ahead: 30,
      },
    },
    {
      name: "builds an unbounded query for all",
      input: { days: "all", status: "pending" } as const,
      expected: {
        status: "pending",
        all: "true",
      },
    },
  ])("$name", ({ input, expected }) => {
    expect(buildPendingItemsQuery(input.days, input.status)).toEqual(expected);
  });
});
