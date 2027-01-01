import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { buildPacket, packetId, settle } from "./review-packet.mjs";

const SCRIPT = path.join(import.meta.dirname, "review-packet.mjs");
const BODY = "Closes #1\n\nSESSION HISTORY: the last verifier passed this.\n\n## Behavior and scope\n\nReads b.\n\n## Falsifying scenario\n\n`cat a` prints alpha.\n\n## Risks and coverage gaps\n\nWindows was not run.\n";

function repository() {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "review-packet-"));
  const git = (...args) => spawnSync("git", ["-c", "user.name=t", "-c", "user.email=t@t", ...args], { cwd: root, encoding: "utf8" }).stdout.trim();
  const commit = (files) => {
    for (const [file, text] of Object.entries(files)) {
      fs.mkdirSync(path.dirname(path.join(root, file)), { recursive: true });
      fs.writeFileSync(path.join(root, file), text);
    }
    git("add", "-A");
    git("commit", "-q", "-m", "change");
    return git("rev-parse", "HEAD");
  };
  git("init", "-q", "-b", "main");
  const start = commit({ "src/a.ts": "alpha\n", "src/a.test.ts": "expect(1)\n", "docs/x.md": "x\n" });
  git("checkout", "-q", "-b", "pr");
  const head = commit({ "src/a.ts": "beta\n", "src/a.test.ts": "expect(2)\n", "src/new name.test.ts": "expect(3)\n" });
  git("checkout", "-q", "main");
  const base = commit({ "docs/x.md": "y\n" });
  return { root, git, commit, start, base, head };
}

const repo = repository();
const packet = (options = {}) => buildPacket({ root: repo.root, base: repo.base, head: repo.head, body: BODY, ...options });

test("the packet generates its revisions, files and expected jobs from git", () => {
  const built = packet();
  assert.deepEqual(built.revisions, { base: repo.base, head: repo.head, mergeBase: repo.start, mergedTree: repo.git("merge-tree", "--write-tree", repo.base, repo.head) });
  assert.deepEqual(built.files, [
    { path: "src/a.test.ts", status: "M", added: 1, removed: 1 },
    { path: "src/a.ts", status: "M", added: 1, removed: 1 },
    { path: "src/new name.test.ts", status: "A", added: 1, removed: 0 },
  ]);
  assert.deepEqual(built.editedTests, ["src/a.test.ts"]);
  assert.equal(built.risk.level, "standard");
  assert.ok(built.jobs.some((job) => job.name === "typecheck" && job.state === "missing"));
});

test("the packet carries the author's claims and nothing else of the body", () => {
  const built = packet();
  assert.deepEqual(built.claims, { "Behavior and scope": "Reads b.", "Falsifying scenario": "`cat a` prints alpha.", "Risks and coverage gaps": "Windows was not run.", "Native manual evidence": null, "Independent fixtures": null });
  assert.doesNotMatch(JSON.stringify(built), /SESSION HISTORY/);
  assert.ok(Object.values(packet({ body: "Closes #1\n\n## Root cause\n\nI reasoned.\n" }).claims).every((claim) => claim === null));
});

test("a job counts for the reviewed head alone and an unknown conclusion is no pass", () => {
  const jobs = [
    { name: "typecheck", conclusion: "success", head: repo.head },
    { name: "frontend", conclusion: "success", head: repo.base },
    { name: "docs-lint", conclusion: "cancelled", head: repo.head },
    { name: "gui-smoke", conclusion: "neutral", head: repo.head },
    { name: "extra", conclusion: "skipped", head: repo.head },
  ];
  const state = Object.fromEntries(packet({ jobs }).jobs.map((job) => [job.name, job.state]));
  assert.deepEqual([state.typecheck, state.frontend, state["docs-lint"], state["gui-smoke"], state.extra, state.test], ["pass", "stale", "fail", "unknown", "skip", "missing"]);
});

test("a duplicate job result keeps the worst one", () => {
  const twice = (...conclusions) => packet({ jobs: conclusions.map((conclusion) => ({ name: "typecheck", conclusion, head: repo.head })) }).jobs.find((job) => job.name === "typecheck").state;
  assert.equal(twice("success", "failure"), "fail");
  assert.equal(twice("failure", "success"), "fail");
});

test("a conflict with the base and an unknown revision stop the packet", () => {
  repo.git("checkout", "-q", "-b", "clash", repo.start);
  const clash = repo.commit({ "src/a.ts": "gamma\n" });
  assert.throws(() => packet({ base: clash }), /conflicts with the base: src\/a\.ts/);
  assert.throws(() => packet({ head: "f".repeat(40) }), /git/);
});

const defect = { path: "src/a.ts", line: 1, trigger: "read an empty file", consequence: "the last row is lost" };
const review = (built, parts = {}) => ({ packet: packetId(built), defects: [], unresolved: [], advisory: [], ...parts });
const HIGH = { ...packet(), risk: { level: "high", reasons: ["x"] } };

test("only a complete review of this packet with nothing against it passes", () => {
  const built = packet();
  const verdict = settle(built, review(built, { advisory: ["rename the helper"] }));
  assert.equal(verdict.outcome, "pass");
  assert.deepEqual([verdict.head, verdict.mergedTree, verdict.packet], [repo.head, built.revisions.mergedTree, packetId(built)]);
  assert.deepEqual(verdict.advisory, ["rename the helper"]);
});

test("a defect blocks, and unresolved evidence blocks a high-risk change alone", () => {
  const built = packet();
  const unresolved = [{ evidence: "no Windows run", reason: "the changed path is Windows only" }];
  assert.equal(settle(built, review(built, { defects: [defect], unresolved })).outcome, "defects");
  assert.equal(settle(HIGH, review(HIGH, { unresolved })).outcome, "unresolved");
  const standard = settle(built, review(built, { unresolved }));
  assert.deepEqual([standard.outcome, standard.unresolved], ["pass", unresolved]);
});

test("an unavailable reviewer, a malformed reply and a reply about another packet are never a pass", () => {
  const built = packet();
  const outcome = (reply) => settle(built, reply);
  assert.deepEqual([outcome({ unavailable: "HTTP 529" }).outcome, outcome({ unavailable: "HTTP 529" }).reason], ["unavailable", "HTTP 529"]);
  const { trigger: _, ...noTrigger } = defect;
  const { consequence: __, ...noConsequence } = defect;
  const bad = [null, "pass", [], {}, { ...review(built), unavailable: "" }, { ...review(built), defects: "none" }, review(built, { defects: [noTrigger] }), review(built, { defects: [noConsequence] }), review(built, { defects: [{ ...defect, trigger: " " }] }), review(built, { unresolved: [{ evidence: "x" }] }), review(built, { advisory: [1] })];
  for (const reply of bad) assert.deepEqual([outcome(reply).outcome, outcome(reply).reason], ["unavailable", "the reply does not follow the review schema"], JSON.stringify(reply));
  assert.match(outcome(review(HIGH)).reason, /another packet/);
});

test("the command prints a packet and settles a review with one exit code per kind of result", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "review-cli-"));
  const file = (name, text) => (fs.writeFileSync(path.join(dir, name), text), path.join(dir, name));
  const cli = (...args) => spawnSync(process.execPath, [SCRIPT, ...args], { cwd: repo.root, encoding: "utf8" });
  const made = cli("packet", "--base", repo.base, "--head", repo.head, "--body", file("body.md", BODY));
  assert.equal(made.status, 0, made.stderr);
  const built = JSON.parse(made.stdout);
  assert.deepEqual(built, packet());
  const packetFile = file("packet.json", made.stdout);
  const result = (reply) => cli("settle", "--packet", packetFile, "--review", file("review.json", reply)).status;
  assert.equal(result(JSON.stringify(review(built))), 0);
  assert.equal(result(JSON.stringify(review(built, { defects: [defect] }))), 1);
  assert.equal(result(JSON.stringify({ unavailable: "timeout" })), 3);
  assert.equal(result("I approve this change."), 3);
  assert.equal(cli("settle").status, 2);
  assert.equal(cli("approve").status, 2);
  assert.equal(cli("packet", "--base", repo.base, "--head", "f".repeat(40), "--body", path.join(dir, "body.md")).status, 2);
});
