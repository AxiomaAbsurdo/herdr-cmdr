// Dependency-free extraction of the pure Slack state machine from mods/cc-status/slack.js,
// for rust-anything porting. The fs-backed loadState/saveState and the slackPrompt/schema
// constants stay in the mod; this module is the sync core.

export const emptyState = () => ({ me: null, lastAt: 0, items: [], dismissed: [], handled: [], runs: [] });

// Folds one sweep's answer into the state; returns the asks that are new and worth a toast.
export function merge(state, out, now) {
  if (out.me?.id) state.me = out.me;
  const fresh = [];
  for (const it of out.items ?? []) {
    if (!it.permalink || state.dismissed.includes(it.permalink)) continue;
    const old = state.items.find((x) => x.permalink === it.permalink);
    if (old) Object.assign(old, { ...it, ticked: old.ticked, tickedAt: old.tickedAt, at: old.at });
    else { state.items.push({ ...it, at: now, ticked: false, tickedAt: null }); if (it.kind === "ask" && (it.urgent || it.due)) fresh.push(it); }
  }
  for (const p of out.resolved ?? []) {
    const x = state.items.find((i) => i.permalink === p);
    if (x && !x.ticked) { Object.assign(x, { ticked: true, tickedAt: now, by: "sweep" }); logHandled(state, x, now); }
  }
  // Ticked a week ago: forget it, and don't let a later sweep bring it back.
  for (const x of state.items.filter((i) => i.ticked && now - i.tickedAt > 7 * 86_400_000)) state.dismissed.push(x.permalink);
  state.items = state.items.filter((i) => !state.dismissed.includes(i.permalink));
  state.dismissed = state.dismissed.slice(-500);
  state.lastAt = now;
  return fresh;
}

// Asks you handled (ticked, or replied to so the sweep resolved them), kept for the standup even after Clear.
// Skipped asks and FYIs stay out. Two weeks are kept.
function logHandled(state, x, now) {
  if (x.kind !== "ask") return;
  state.handled = [...(state.handled ?? []).filter((h) => h.permalink !== x.permalink && now - h.at < 14 * 86_400_000),
    { permalink: x.permalink, from: x.from, channel: x.channel, text: x.text, by: x.by, at: now }];
}
const unlog = (state, permalink) => { state.handled = (state.handled ?? []).filter((h) => h.permalink !== permalink); };

// Ticks, skips, undos and clears from the Inbox (shared "cc.slack.action").
export function apply(state, action, now) {
  const ids = new Set(action.ids ?? []);
  for (const x of state.items) {
    if (!ids.has(x.permalink)) continue;
    if (action.op === "tick") { Object.assign(x, { ticked: true, tickedAt: now, by: "you" }); logHandled(state, x, now); }
    if (action.op === "skip") { Object.assign(x, { ticked: true, tickedAt: now, by: "skipped" }); unlog(state, x.permalink); }
    if (action.op === "untick") { Object.assign(x, { ticked: false, tickedAt: null, by: null }); unlog(state, x.permalink); }
  }
  if (action.op === "clear") {
    for (const x of state.items.filter((i) => i.ticked)) state.dismissed.push(x.permalink);
    state.items = state.items.filter((i) => !i.ticked);
  }
}

// What the Inbox needs: open items, ticked today, and how the sweep is doing.
export function publish(state, status) {
  const today = new Date().setHours(0, 0, 0, 0);
  return {
    ...status,
    items: state.items.filter((i) => !i.ticked || i.tickedAt >= today),
    lastAt: state.lastAt,
  };
}
