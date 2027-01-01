import { expect, test } from "vitest";
import { draft, build, asMoney, integer } from "./contract-form";

test.each(["1.5", "1a", "0", "-1", "4294967296", ""])("rejects invalid interval %s", (v) => {
  expect(() => integer(v, "cycle")).toThrow();
});
test("amount input preserves decimal digits and validates grouping", () => {
  expect(asMoney({ amount: "1,234.50", currency: "USD" }, "price")).toEqual({
    amount: "1234.50",
    currency: "USD",
  });
  expect(() => asMoney({ amount: "12,00", currency: "JPY" }, "price")).toThrow("桁区切り");
});
test("untouched default does not require a date", () => {
  const d = draft(null);
  d.title = "Video";
  expect(build(d, null, false).command.terms?.billing).toEqual({ kind: "unspecified" });
  d.changedCycle = true;
  expect(() => build(d, null, true)).toThrow();
});
test("preview omits incomplete prices without changing save input", () => {
  const d = draft(null, "2027-01-30");
  d.title = "Video";
  d.price.amount = "1,";
  const result = build(d, null, true);
  expect(result.command.terms?.pricing).toBeNull();
  expect(result.command.terms?.billing.kind).toBe("recurring");
  expect(() => build(d, null, false)).toThrow();
});
