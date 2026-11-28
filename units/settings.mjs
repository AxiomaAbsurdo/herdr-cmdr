// Dependency-free extraction of the pure core of mods/cc-status/settings.js, for rust-anything porting.
// The fs-backed loadSettings/saveSettings stay in the mod (async shell); this module is the sync core.

export const DEFAULTS = {
  repoRoots: null, // null: the parent folders of the repos open in Herdr
  github: { enabled: true, everyMin: 3, reviews: "direct" },
  linear: { enabled: true, everyMin: 15, hours: [7, 22], model: "haiku" },
  slack: { enabled: false, everyMin: 60, hours: [9, 19], model: "sonnet" },
  standup: { enabled: false, times: [23], weekdaysOnly: true, cutover: 18, model: "sonnet" },
  usage: { claude: true, codex: true },
  demo: false, // sample data and no fetching, for scripts/preview.mjs
};

const isObject = (v) => v && typeof v === "object" && !Array.isArray(v);

// Defaults under whatever the file sets, one level deep, so a new setting appears without editing the file.
export function withDefaults(s) {
  const out = {};
  for (const [k, v] of Object.entries(DEFAULTS)) out[k] = isObject(v) ? { ...v, ...(isObject(s?.[k]) ? s[k] : {}) } : s?.[k] !== undefined ? s[k] : v;
  return out;
}

export function patch(s, p) {
  const out = { ...s };
  for (const [k, v] of Object.entries(p ?? {})) out[k] = isObject(v) && isObject(s[k]) ? { ...s[k], ...v } : v;
  return out;
}

// [from, to) in local hours; [0, 24] is all day, and a range can wrap past midnight.
export const inHours = (h, [from, to]) => (from <= to ? h >= from && h < to : h >= from || h < to);
