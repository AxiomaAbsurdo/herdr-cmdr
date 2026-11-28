import { test } from "node:test";
import assert from "node:assert";
import { label, clamp, ms, backoff } from "./usage.mjs";

test("label maps 300 and 10080 to names", () => {
  assert.equal(label(300), "5-hour");
  assert.equal(label(10080), "Weekly");
});

test("label falls back to whole hours", () => {
  assert.equal(label(360), "6h");
  assert.equal(label(90), "2h"); // Math.round(1.5) = 2
  assert.equal(label(30), "1h"); // Math.round(0.5) = 1
});

test("label for falsy minutes is Limit", () => {
  assert.equal(label(0), "Limit");
  assert.equal(label(null), "Limit");
  assert.equal(label(""), "Limit");
});

test("clamp bounds to 0..100", () => {
  assert.equal(clamp(-5), 0);
  assert.equal(clamp(50), 50);
  assert.equal(clamp(150), 100);
});

test("clamp returns NaN for NaN", () => {
  assert.ok(Number.isNaN(clamp(NaN)));
});

test("ms multiplies seconds by 1000", () => {
  assert.equal(ms(300), 300000);
  assert.equal(ms(0), 0);
});

test("ms passes large numbers through", () => {
  assert.equal(ms(1e12), 1e12);
  assert.equal(ms(2000000000000), 2000000000000);
});

test("ms parses date strings", () => {
  assert.equal(ms("2026-11-28"), Date.parse("2026-11-28"));
  assert.equal(ms("2026-11-28T12:00:00Z"), Date.parse("2026-11-28T12:00:00Z"));
});

test("ms returns null for falsy non-numbers", () => {
  assert.equal(ms(null), null);
  assert.equal(ms(undefined), null);
  assert.equal(ms(""), null);
});

test("backoff 3/6/12/15 minutes", () => {
  assert.equal(backoff(0), 180000);
  assert.equal(backoff(1), 180000);
  assert.equal(backoff(2), 360000);
  assert.equal(backoff(3), 720000);
  assert.equal(backoff(4), 900000);
  assert.equal(backoff(8), 900000);
});

test("backoff retryAfter above the cap wins", () => {
  assert.equal(backoff(0, 4000), 3600000); // capped at 3600s = 1h
  assert.equal(backoff(8, 100), 900000);
});
