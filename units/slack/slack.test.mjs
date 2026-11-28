import { test } from "node:test";
import assert from "node:assert";
import { emptyState, merge, apply, publish } from "./slack.mjs";

const DAY = 86_400_000;

test("emptyState has the initial shape", () => {
  const s = emptyState();
  assert.deepEqual(s.me, null);
  assert.equal(s.lastAt, 0);
  assert.deepEqual(s.items, []);
  assert.deepEqual(s.dismissed, []);
  assert.deepEqual(s.handled, []);
  assert.deepEqual(s.runs, []);
});

test("merge adds a new ask and returns it as fresh when urgent", () => {
  const s = emptyState();
  const fresh = merge(s, { items: [{ permalink: "p1", kind: "ask", from: "A", channel: "DM", text: "t", urgent: true }] }, 1000);
  assert.equal(s.items.length, 1);
  assert.equal(s.items[0].permalink, "p1");
  assert.equal(s.items[0].at, 1000);
  assert.equal(s.items[0].ticked, false);
  assert.equal(s.items[0].tickedAt, null);
  assert.equal(fresh.length, 1);
  assert.equal(fresh[0].permalink, "p1");
});

test("merge does not toast a new fyi, non-urgent ask, or ask with only due unset", () => {
  const s = emptyState();
  const fresh = merge(s, { items: [
    { permalink: "f1", kind: "fyi", from: "A", channel: "DM", text: "t" },
    { permalink: "a1", kind: "ask", from: "A", channel: "DM", text: "t", due: "tomorrow" },
  ] }, 1000);
  assert.equal(s.items.length, 2);
  assert.equal(fresh.length, 1);
  assert.equal(fresh[0].permalink, "a1");
});

test("merge skips items already dismissed and items with no permalink", () => {
  const s = emptyState();
  s.dismissed = ["gone"];
  const fresh = merge(s, { items: [
    { permalink: "gone", kind: "ask", from: "A", channel: "DM", text: "t", urgent: true },
    { kind: "ask", from: "A", channel: "DM", text: "t", urgent: true },
  ] }, 1000);
  assert.equal(s.items.length, 0);
  assert.equal(fresh.length, 0);
});

test("merge updates an existing item in place, preserving ticked/tickedAt/at", () => {
  const s = emptyState();
  s.items.push({ permalink: "p1", kind: "ask", from: "A", channel: "DM", text: "old", urgent: false, at: 100, ticked: true, tickedAt: 200, by: "you" });
  const fresh = merge(s, { items: [{ permalink: "p1", kind: "ask", from: "B", channel: "DM", text: "new", urgent: true }] }, 1000);
  assert.equal(s.items.length, 1);
  assert.equal(s.items[0].text, "new");
  assert.equal(s.items[0].from, "B");
  assert.equal(s.items[0].at, 100);
  assert.equal(s.items[0].ticked, true);
  assert.equal(s.items[0].tickedAt, 200);
  assert.equal(fresh.length, 0);
});

test("merge resolves a sweep-ticked ask into handled", () => {
  const s = emptyState();
  s.items.push({ permalink: "p1", kind: "ask", from: "A", channel: "DM", text: "t", urgent: false, at: 100, ticked: false, tickedAt: null });
  merge(s, { resolved: ["p1"] }, 1000);
  assert.equal(s.items[0].ticked, true);
  assert.equal(s.items[0].tickedAt, 1000);
  assert.equal(s.items[0].by, "sweep");
  assert.equal(s.handled.length, 1);
  assert.equal(s.handled[0].permalink, "p1");
  assert.equal(s.handled[0].by, "sweep");
  assert.equal(s.handled[0].at, 1000);
});

test("merge does not re-resolve an already-ticked item", () => {
  const s = emptyState();
  s.items.push({ permalink: "p1", kind: "ask", from: "A", channel: "DM", text: "t", urgent: false, at: 100, ticked: true, tickedAt: 500, by: "you" });
  merge(s, { resolved: ["p1"] }, 1000);
  assert.equal(s.items[0].tickedAt, 500);
  assert.equal(s.handled.length, 0);
});

test("merge prunes handled entries older than two weeks in logHandled", () => {
  const s = emptyState();
  s.handled = [
    { permalink: "old", from: "A", channel: "DM", text: "t", by: "you", at: 1000 },
    { permalink: "recent", from: "A", channel: "DM", text: "t", by: "you", at: 1000 + 13 * DAY },
  ];
  s.items.push({ permalink: "p1", kind: "ask", from: "A", channel: "DM", text: "t", urgent: false, at: 100, ticked: false, tickedAt: null });
  merge(s, { resolved: ["p1"] }, 1000 + 14 * DAY);
  assert.equal(s.handled.length, 2);
  assert.ok(s.handled.some((h) => h.permalink === "recent"));
  assert.ok(s.handled.some((h) => h.permalink === "p1"));
  assert.ok(!s.handled.some((h) => h.permalink === "old"));
});

test("merge prunes items ticked more than 7 days ago into dismissed", () => {
  const s = emptyState();
  s.items.push({ permalink: "stale", kind: "ask", from: "A", channel: "DM", text: "t", urgent: false, at: 100, ticked: true, tickedAt: 0 });
  s.items.push({ permalink: "fresh", kind: "ask", from: "A", channel: "DM", text: "t", urgent: false, at: 100, ticked: true, tickedAt: 1000 + 6 * DAY });
  merge(s, { items: [] }, 1000 + 8 * DAY);
  assert.ok(s.dismissed.includes("stale"));
  assert.ok(!s.dismissed.includes("fresh"));
  assert.equal(s.items.length, 1);
  assert.equal(s.items[0].permalink, "fresh");
});

test("apply tick logs handled and marks the item", () => {
  const s = emptyState();
  s.items.push({ permalink: "p1", kind: "ask", from: "A", channel: "DM", text: "t", urgent: false, at: 100, ticked: false, tickedAt: null });
  apply(s, { op: "tick", ids: ["p1"] }, 1000);
  assert.equal(s.items[0].ticked, true);
  assert.equal(s.items[0].by, "you");
  assert.equal(s.items[0].tickedAt, 1000);
  assert.equal(s.handled.length, 1);
  assert.equal(s.handled[0].by, "you");
});

test("apply skip unlogs and marks skipped", () => {
  const s = emptyState();
  s.handled = [{ permalink: "p1", from: "A", channel: "DM", text: "t", by: "you", at: 100 }];
  s.items.push({ permalink: "p1", kind: "ask", from: "A", channel: "DM", text: "t", urgent: false, at: 100, ticked: false, tickedAt: null });
  apply(s, { op: "skip", ids: ["p1"] }, 1000);
  assert.equal(s.items[0].ticked, true);
  assert.equal(s.items[0].by, "skipped");
  assert.equal(s.handled.length, 0);
});

test("apply untick unlogs and clears the tick", () => {
  const s = emptyState();
  s.handled = [{ permalink: "p1", from: "A", channel: "DM", text: "t", by: "you", at: 100 }];
  s.items.push({ permalink: "p1", kind: "ask", from: "A", channel: "DM", text: "t", urgent: false, at: 100, ticked: true, tickedAt: 50, by: "you" });
  apply(s, { op: "untick", ids: ["p1"] }, 1000);
  assert.equal(s.items[0].ticked, false);
  assert.equal(s.items[0].tickedAt, null);
  assert.equal(s.items[0].by, null);
  assert.equal(s.handled.length, 0);
});

test("apply clear dismisses ticked items and keeps open ones", () => {
  const s = emptyState();
  s.items.push({ permalink: "done", kind: "ask", from: "A", channel: "DM", text: "t", urgent: false, at: 100, ticked: true, tickedAt: 50 });
  s.items.push({ permalink: "open", kind: "ask", from: "A", channel: "DM", text: "t", urgent: false, at: 100, ticked: false, tickedAt: null });
  apply(s, { op: "clear" }, 1000);
  assert.deepEqual(s.items.map((i) => i.permalink), ["open"]);
  assert.ok(s.dismissed.includes("done"));
});

test("apply only touches ids in the action", () => {
  const s = emptyState();
  s.items.push({ permalink: "p1", kind: "ask", from: "A", channel: "DM", text: "t", urgent: false, at: 100, ticked: false, tickedAt: null });
  s.items.push({ permalink: "p2", kind: "ask", from: "A", channel: "DM", text: "t", urgent: false, at: 100, ticked: false, tickedAt: null });
  apply(s, { op: "tick", ids: ["p1"] }, 1000);
  assert.equal(s.items[0].ticked, true);
  assert.equal(s.items[1].ticked, false);
});

test("publish shows open items, ticked today, and drops older ticks", () => {
  const s = emptyState();
  const today = new Date().setHours(0, 0, 0, 0);
  s.items.push({ permalink: "open", kind: "ask", from: "A", channel: "DM", text: "t", urgent: false, at: 100, ticked: false, tickedAt: null });
  s.items.push({ permalink: "today", kind: "ask", from: "A", channel: "DM", text: "t", urgent: false, at: 100, ticked: true, tickedAt: today });
  s.items.push({ permalink: "old", kind: "ask", from: "A", channel: "DM", text: "t", urgent: false, at: 100, ticked: true, tickedAt: today - 1 });
  const out = publish(s, { status: "ok" });
  assert.deepEqual(out.items.map((i) => i.permalink), ["open", "today"]);
  assert.equal(out.status, "ok");
  assert.equal(out.lastAt, 0);
});

test("publish sets lastAt from state", () => {
  const s = emptyState();
  s.lastAt = 4321;
  const out = publish(s, {});
  assert.equal(out.lastAt, 4321);
});
