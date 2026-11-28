// Dependency-free extraction of the pure usage helpers from mods/cc-status/usage.js, for
// rust-anything porting. claudeToken/claudeUsage/codexUsage (Keychain, fetch, shell) stay in the mod.

const USAGE_EVERY = 3 * 60_000;
const MAX_WAIT = 15 * 60_000;

export function label(minutes) {
  return ({ 300: "5-hour", 10080: "Weekly" })[minutes] ?? (minutes ? `${Math.round(minutes / 60)}h` : "Limit");
}

export function clamp(n) {
  return Math.max(0, Math.min(100, Number(n)));
}

export function ms(v) {
  return typeof v === "number" ? (v < 1e12 ? v * 1000 : v) : v ? Date.parse(v) : null;
}

// Next request after a failure: 3, 6, 12, then 15 minutes, or longer if the server asks.
export function backoff(failures, retryAfter = 0) {
  return Math.max(Math.min(USAGE_EVERY * 2 ** Math.max(failures - 1, 0), MAX_WAIT), Math.min(retryAfter, 3600) * 1000);
}
