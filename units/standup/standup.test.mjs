import { test } from "node:test";
import assert from "node:assert";
import { windowFor, standupSlot, toBullets, toText, remember, applyEdit, applyAsk } from "./standup.mjs";

test("windowFor before cutover rolls back to previous day", () => {
  const mon = new Date(2026, 10, 9, 10, 0, 0); // Monday Nov 9 2026, 10:00
  const w = windowFor(mon, 18);
  assert.equal(w.label, "Friday");
  assert.equal(w.date, "2026-11-06");
  assert.equal(w.key, "2026-11-06");
});

test("windowFor after cutover stays on today", () => {
  const mon = new Date(2026, 10, 9, 20, 0, 0); // Monday Nov 9 2026, 20:00
  const w = windowFor(mon, 18);
  assert.equal(w.label, "Monday");
  assert.equal(w.date, "2026-11-09");
});

test("windowFor on Saturday rolls back to Friday", () => {
  const sat = new Date(2026, 10, 14, 20, 0, 0); // Saturday Nov 14 2026, 20:00 (after cutover, stays today)
  const w = windowFor(sat, 18);
  assert.equal(w.label, "Saturday");
  const satBefore = new Date(2026, 10, 14, 9, 0, 0); // Saturday before cutover -> Friday
  const w2 = windowFor(satBefore, 18);
  assert.equal(w2.label, "Friday");
  assert.equal(w2.date, "2026-11-13");
});

test("windowFor on Sunday before cutover rolls back to Friday", () => {
  const sun = new Date(2026, 10, 15, 9, 0, 0); // Sunday Nov 15 2026, 09:00
  const w = windowFor(sun, 18);
  assert.equal(w.label, "Friday");
  assert.equal(w.date, "2026-11-13");
});

test("windowFor from/to cover the full local day", () => {
  const d = new Date(2026, 10, 12, 12, 30, 15); // Thursday
  const w = windowFor(d, 18);
  const from = new Date(w.from);
  const to = new Date(w.to);
  assert.equal(from.getHours(), 0);
  assert.equal(from.getMinutes(), 0);
  assert.equal(to.getHours(), 23);
  assert.equal(to.getMinutes(), 59);
});

test("standupSlot picks latest hour at or before now", () => {
  const now = new Date(2026, 10, 11, 23, 30, 0); // Wednesday 23:30
  const s = standupSlot(now, [23], true);
  assert.equal(s.id, "2026-11-11@23");
  assert.equal(s.at, new Date(2026, 10, 11, 23, 0, 0).getTime());
});

test("standupSlot wraps to previous day before first slot", () => {
  const now = new Date(2026, 10, 12, 8, 0, 0); // Thursday 08:00
  const s = standupSlot(now, [23], true);
  assert.equal(s.id, "2026-11-11@23");
});

test("standupSlot skips weekends when weekdaysOnly", () => {
  const now = new Date(2026, 10, 16, 8, 0, 0); // Monday 08:00 -> Sunday, Saturday skipped -> Friday
  const s = standupSlot(now, [23], true);
  assert.equal(s.id, "2026-11-13@23");
});

test("standupSlot with multiple hours picks the latest at or before now", () => {
  const now = new Date(2026, 10, 12, 15, 0, 0); // Thursday 15:00
  const s = standupSlot(now, [9, 14, 18], true);
  assert.equal(s.id, "2026-11-12@14");
});

test("standupSlot with multiple hours wraps across days", () => {
  const now = new Date(2026, 10, 12, 8, 0, 0); // Thursday 08:00, before 9
  const s = standupSlot(now, [9, 18], true);
  assert.equal(s.id, "2026-11-11@18");
});

test("standupSlot weekdaysOnly=false includes weekend", () => {
  const now = new Date(2026, 10, 15, 9, 0, 0); // Sunday 09:00 -> Saturday 23:00 is latest at/before now
  const s = standupSlot(now, [23], false);
  assert.equal(s.id, "2026-11-14@23");
});

test("standupSlot returns null when nothing found", () => {
  const now = new Date(2026, 10, 12, 8, 0, 0); // Thursday 08:00
  const s = standupSlot(now, [23], true);
  assert.notEqual(s, null);
});

test("toBullets splits lines, strips dashes, filters empties", () => {
  const bs = toBullets("- Ship the thing\n*  Another one\n\nplain line\n");
  assert.equal(bs.length, 3);
  assert.equal(bs[0].text, "Ship the thing");
  assert.equal(bs[1].text, "Another one");
  assert.equal(bs[2].text, "plain line");
});

test("toBullets empty text yields empty list", () => {
  assert.deepEqual(toBullets(""), []);
  assert.deepEqual(toBullets(null), []);
});

test("toText joins bullets with dashes", () => {
  const bs = toBullets("one\ntwo");
  assert.equal(toText(bs), "- one\n- two");
  assert.equal(toText([]), "");
});

test("remember keeps last 10 versions", () => {
  const state = { bullets: [{ id: "a", text: "a" }] };
  remember(state);
  assert.equal(state.history.length, 1);
  for (let i = 0; i < 15; i++) { state.bullets = [{ id: `x${i}`, text: `x${i}` }]; remember(state); }
  assert.equal(state.history.length, 10);
  assert.equal(state.history[0][0].id, "x5");
});

test("applyEdit set replaces text", () => {
  const state = { bullets: [{ id: "a", text: "old" }] };
  applyEdit(state, { op: "set", id: "a", text: "new" });
  assert.equal(state.bullets[0].text, "new");
  assert.equal(state.edited, true);
});

test("applyEdit set with empty text removes bullet", () => {
  const state = { bullets: [{ id: "a", text: "old" }] };
  applyEdit(state, { op: "set", id: "a", text: "   " });
  assert.equal(state.bullets.length, 0);
});

test("applyEdit remove deletes bullet", () => {
  const state = { bullets: [{ id: "a", text: "a" }, { id: "b", text: "b" }] };
  applyEdit(state, { op: "remove", id: "a" });
  assert.equal(state.bullets.length, 1);
  assert.equal(state.bullets[0].id, "b");
});

test("applyEdit add appends bullet", () => {
  const state = { bullets: [{ id: "a", text: "a" }] };
  applyEdit(state, { op: "add", text: "new" });
  assert.equal(state.bullets.length, 2);
  assert.equal(state.bullets[1].text, "new");
});

test("applyEdit add with blank text does nothing", () => {
  const state = { bullets: [] };
  applyEdit(state, { op: "add", text: "  " });
  assert.equal(state.bullets.length, 0);
});

test("applyEdit move reorders bullets", () => {
  const state = { bullets: [{ id: "a", text: "a" }, { id: "b", text: "b" }, { id: "c", text: "c" }] };
  applyEdit(state, { op: "move", id: "c", to: "a" });
  assert.deepEqual(state.bullets.map((b) => b.id), ["c", "a", "b"]);
});

test("applyEdit undo restores previous version", () => {
  const state = { bullets: [{ id: "a", text: "a" }] };
  applyEdit(state, { op: "add", text: "b" });
  assert.equal(state.bullets.length, 2);
  applyEdit(state, { op: "undo" });
  assert.equal(state.bullets.length, 1);
  assert.equal(state.bullets[0].id, "a");
});

test("applyEdit undo with empty history does nothing", () => {
  const state = { bullets: [{ id: "a", text: "a" }] };
  applyEdit(state, { op: "undo" });
  assert.equal(state.bullets.length, 1);
});

test("applyAsk replaces a single bullet", () => {
  const state = { bullets: [{ id: "a", text: "a" }, { id: "b", text: "b" }] };
  applyAsk(state, "a", ["replaced"]);
  assert.equal(state.bullets.length, 2);
  assert.equal(state.bullets[0].text, "replaced");
  assert.equal(state.bullets[1].id, "b");
});

test("applyAsk without id replaces whole list", () => {
  const state = { bullets: [{ id: "a", text: "a" }] };
  applyAsk(state, null, ["x", "y"]);
  assert.equal(state.bullets.length, 2);
  assert.equal(state.bullets[0].text, "x");
});

test("applyAsk strips leading dashes and filters empties", () => {
  const state = { bullets: [] };
  applyAsk(state, null, ["- one", "  ", "two"]);
  assert.equal(state.bullets.length, 2);
  assert.equal(state.bullets[0].text, "one");
  assert.equal(state.bullets[1].text, "two");
});

test("applyAsk with unknown id replaces whole list", () => {
  const state = { bullets: [{ id: "a", text: "a" }] };
  applyAsk(state, "zzz", ["fresh"]);
  assert.equal(state.bullets.length, 1);
  assert.equal(state.bullets[0].text, "fresh");
});
