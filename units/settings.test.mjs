import { test } from "node:test";
import assert from "node:assert";
import { DEFAULTS, withDefaults, patch, inHours } from "./settings.mjs";

test("withDefaults fills every gap from DEFAULTS", () => {
  const s = withDefaults({});
  assert.deepEqual(s.github, DEFAULTS.github);
  assert.deepEqual(s.linear, DEFAULTS.linear);
  assert.deepEqual(s.slack, DEFAULTS.slack);
  assert.deepEqual(s.standup, DEFAULTS.standup);
  assert.deepEqual(s.usage, DEFAULTS.usage);
  assert.equal(s.repoRoots, null);
  assert.equal(s.demo, false);
});

test("withDefaults keeps a nested value and fills its siblings", () => {
  const s = withDefaults({ github: { enabled: false } });
  assert.equal(s.github.enabled, false);
  assert.equal(s.github.everyMin, 3);
  assert.equal(s.github.reviews, "direct");
});

test("withDefaults replaces a scalar when set, else uses the default", () => {
  const s = withDefaults({ repoRoots: ["/a"], demo: true });
  assert.deepEqual(s.repoRoots, ["/a"]);
  assert.equal(s.demo, true);
});

test("patch merges nested objects one level deep", () => {
  const base = withDefaults({});
  const out = patch(base, { github: { everyMin: 5 }, repoRoots: ["/x"] });
  assert.equal(out.github.everyMin, 5);
  assert.equal(out.github.enabled, true); // untouched sibling survives
  assert.deepEqual(out.repoRoots, ["/x"]);
});

test("patch replaces non-object values outright", () => {
  const out = patch(withDefaults({}), { demo: true });
  assert.equal(out.demo, true);
});

test("inHours inside a normal range", () => {
  assert.equal(inHours(9, [7, 22]), true);
  assert.equal(inHours(22, [7, 22]), false);
  assert.equal(inHours(6, [7, 22]), false);
});

test("inHours wraps past midnight", () => {
  assert.equal(inHours(23, [21, 3]), true);
  assert.equal(inHours(1, [21, 3]), true);
  assert.equal(inHours(10, [21, 3]), false);
});

test("inHours all-day range", () => {
  assert.equal(inHours(0, [0, 24]), true);
  assert.equal(inHours(23, [0, 24]), true);
});
