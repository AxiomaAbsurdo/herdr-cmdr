import { test } from "node:test";
import assert from "node:assert";
import { teamsOf, issueFor, linkOf, keyOf } from "./branch.mjs";

const issues = [
  { identifier: "ENG-412", branchName: "feature/eng-412-auth", title: "Add auth" },
  { identifier: "INFRA-7", branchName: null, title: "Scale CI" },
  { identifier: "ENG-99", branchName: "fix/eng-99", title: "Fix leak" },
];

test("teamsOf dedupes and lowercases the team prefixes", () => {
  assert.deepEqual(teamsOf(issues), ["eng", "infra"]);
});

test("issueFor matches the exact branchName", () => {
  assert.equal(issueFor("feature/eng-412-auth", issues).identifier, "ENG-412");
});

test("issueFor matches a branch that contains the identifier", () => {
  assert.equal(issueFor("wip/eng-99-fix-leak", issues).identifier, "ENG-99");
});

test("issueFor matches case-insensitively", () => {
  assert.equal(issueFor("FIX/ENG-99", issues).identifier, "ENG-99");
});

test("issueFor returns null for an unrelated branch", () => {
  assert.equal(issueFor("main", issues), null);
});

test("issueFor returns null for an empty branch", () => {
  assert.equal(issueFor("", issues), null);
});

test("linkOf returns the first branch that belongs to the issue", () => {
  assert.equal(linkOf(issues[0], ["other", "feature/eng-412-auth", "feature/eng-412-auth-2"]), "feature/eng-412-auth");
});

test("linkOf matches a branch containing the identifier", () => {
  const i = { identifier: "ENG-412", branchName: null };
  assert.equal(linkOf(i, ["wip/eng-412-fix"]), "wip/eng-412-fix");
});

test("linkOf returns null when no branch belongs", () => {
  assert.equal(linkOf(issues[0], ["main", "dev"]), null);
});

test("keyOf returns the matched identifier", () => {
  assert.equal(keyOf("feature/eng-412-auth", issues), "ENG-412");
});

test("keyOf falls back to the team regex on the branch", () => {
  assert.equal(keyOf("eng-500-fix", issues), "ENG-500");
});

test("keyOf falls back to the team regex mid-branch", () => {
  assert.equal(keyOf("fix/eng-501-crash", issues), "ENG-501");
});

test("keyOf returns null when nothing matches", () => {
  assert.equal(keyOf("main", issues), null);
});
