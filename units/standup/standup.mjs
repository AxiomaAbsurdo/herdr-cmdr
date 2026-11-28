// Dependency-free extraction of the pure core of mods/cc-status/standup.js, for rust-anything porting.
// The Herdr-backed repos/gatherLocal/standupPrompt/askPrompt stay in the mod; this module is the sync core.

const DAY = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

// Before the cut-over hour (default 18:00): the previous working day (Friday on Monday). From it: today.
export function windowFor(now = new Date(), cutover = 18) {
  const d = new Date(now);
  if (d.getHours() < cutover) {
    d.setDate(d.getDate() - 1);
    while (d.getDay() === 0 || d.getDay() === 6) d.setDate(d.getDate() - 1);
  }
  const from = new Date(d); from.setHours(0, 0, 0, 0);
  const to = new Date(d); to.setHours(23, 59, 59, 999);
  const ymd = (x) => `${x.getFullYear()}-${String(x.getMonth() + 1).padStart(2, "0")}-${String(x.getDate()).padStart(2, "0")}`;
  return { key: ymd(d), date: ymd(d), label: DAY[d.getDay()], from: from.getTime(), to: to.getTime() };
}

// The latest scheduled time at or before now, in this Mac's time zone: { id: "2026-11-11@23", at }.
// hours: settings' standup.times; weekdaysOnly skips Saturday and Sunday.
export function standupSlot(now = new Date(), hours = [23], weekdaysOnly = true) {
  for (let back = 0; back < 4; back++) {
    const d = new Date(now);
    d.setDate(d.getDate() - back);
    if (weekdaysOnly && (d.getDay() === 0 || d.getDay() === 6)) continue;
    for (const h of [...hours].sort((a, b) => b - a)) {
      d.setHours(h, 0, 0, 0);
      if (d <= now) return { id: `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}@${h}`, at: d.getTime() };
    }
  }
  return null;
}

// The draft as bullets you can edit, remove, reorder and ask about; text is what Copy puts on the clipboard.
let seq = 0;
const newId = () => `b${Date.now().toString(36)}${(seq++).toString(36)}`;
export function toBullets(text) {
  return (text ?? "").split("\n")
    .map((l) => l.replace(/^\s*[-*•]\s+/, "").trim()).filter(Boolean).map((t) => ({ id: newId(), text: t }));
}
export function toText(bullets) {
  return (bullets ?? []).map((b) => `- ${b.text}`).join("\n");
}

// Keeps the last 10 versions for Undo.
export function remember(state) {
  state.history = [...(state.history ?? []), (state.bullets ?? []).map((b) => ({ ...b }))].slice(-10);
}

export function applyEdit(state, a) {
  if (a.op === "undo") {
    const prev = state.history?.pop();
    if (prev) state.bullets = prev;
    return;
  }
  remember(state);
  const b = state.bullets ?? [];
  const i = b.findIndex((x) => x.id === a.id);
  if (a.op === "set" && i >= 0) { if (a.text.trim()) b[i].text = a.text.trim(); else b.splice(i, 1); }
  if (a.op === "remove" && i >= 0) b.splice(i, 1);
  if (a.op === "add" && a.text?.trim()) b.push({ id: newId(), text: a.text.trim() });
  if (a.op === "move") {
    const to = b.findIndex((x) => x.id === a.to);
    if (i >= 0 && to >= 0 && i !== to) b.splice(to, 0, ...b.splice(i, 1));
  }
  state.bullets = b;
  state.edited = true;
}

// Bullets after an ask: the whole list, or the asked bullet replaced by what came back.
export function applyAsk(state, id, out) {
  remember(state);
  const fresh = out.map((t) => ({ id: newId(), text: t.replace(/^\s*[-*•]\s+/, "").trim() })).filter((b) => b.text);
  const i = (state.bullets ?? []).findIndex((b) => b.id === id);
  if (id && i >= 0) state.bullets.splice(i, 1, ...fresh);
  else state.bullets = fresh;
  state.edited = true;
}
