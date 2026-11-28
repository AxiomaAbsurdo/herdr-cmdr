// Dependency-free extraction of the branch<->issue matching shared by cc-board, cc-linear,
// cc-tabs, cc-tasks and cc-task.mjs, for rust-anything porting. The mods read panes and spaces
// from Herdr; this module is the pure core over plain branch and issue data.

// The deduped lowercase team prefixes (the part of an identifier before the first "-") for the
// runtime team regex.
export function teamsOf(issues) {
  return [...new Set((issues ?? []).map((i) => i.identifier.split("-")[0].toLowerCase()))];
}

// The issue a branch belongs to: Linear's own branch name, or any branch that carries the
// identifier (eng-412-...), matched on the lowercased branch.
export function issueFor(branch, issues) {
  const b = (branch ?? "").toLowerCase();
  return b
    ? (issues ?? []).find((i) => b === (i.branchName ?? "").toLowerCase() || b.includes(i.identifier.toLowerCase())) ?? null
    : null;
}

// The first branch (in the list) that belongs to the issue, as cc-linear links them.
export function linkOf(issue, branches) {
  const id = issue.identifier.toLowerCase();
  return (branches ?? []).find((b) => b === issue.branchName || b.toLowerCase().includes(id)) ?? null;
}

// The task key for a branch: the matched issue's identifier, else the team-prefix regex match,
// else null.
export function keyOf(branch, issues) {
  const b = (branch ?? "").toLowerCase();
  const hit = b
    ? (issues ?? []).find((i) => b === (i.branchName ?? "").toLowerCase() || b.includes(i.identifier.toLowerCase()))
    : null;
  if (hit) return hit.identifier;
  const teams = teamsOf(issues);
  const m = b && teams.length ? b.match(new RegExp(`(?:^|[^a-z])(${teams.join("|")})-(\\d+)`)) : null;
  return m ? `${m[1].toUpperCase()}-${m[2]}` : null;
}
