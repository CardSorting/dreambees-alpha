// [LAYER: UI]
import assert from "node:assert/strict";
import test from "node:test";
import { formatMoney } from "../src/types/store.ts";

test("formatMoney formats USD and non-USD currencies", () => {
  assert.equal(formatMoney(3200, "USD"), "$32.00");
  assert.equal(formatMoney(0, "USD"), "$0.00");
  assert.equal(formatMoney(1999, "EUR"), "EUR 19.99");
});
