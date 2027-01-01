import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { cargoMinutes, classify, firstCommitToMerge, graphql, measure, quantile, readLedger, regressions, render, untilCut } from "./throughput-numbers.mjs";

const SCRIPT = path.resolve(import.meta.dirname, "throughput-numbers.mjs");
const REGRESSIONS = fs.readFileSync(path.resolve(import.meta.dirname, "fixtures/throughput-regressions.json"), "utf8");

function pager(prs) {
  const calls = [];
  const run = (args) => {
    calls.push(args);
    const cursor = args.find((arg) => arg.startsWith("c="));
    const start = cursor ? Number(cursor.slice(2)) : 0;
    const nodes = prs.slice(start, start + 20);
    return { status: 0, stdout: JSON.stringify({ data: { repository: { pullRequests: { pageInfo: { endCursor: String(start + 20), hasNextPage: start + 20 < prs.length }, nodes } } } }) };
  };
  return { run, calls };
}

const pr = (number, mergedAt, { lines = 10, paths = ["core/src/lib.rs"], created = mergedAt, commits = [], branch = `feature/issue-${number}-x`, updatedAt = mergedAt } = {}) => ({
  number,
  updatedAt,
  mergedAt,
  createdAt: created,
  headRefName: branch,
  additions: lines,
  deletions: 0,
  files: { nodes: paths.map((p) => ({ path: p })) },
  commits: { nodes: commits.map((authoredDate) => ({ commit: { authoredDate } })) },
});

const hourly = (count) =>
  Array.from({ length: count }, (_, i) => {
    const merged = Date.parse("2026-11-24T23:00:00Z") - i * 36e5;
    return pr(1000 - i, new Date(merged).toISOString(), { created: new Date(merged - ((i % 4) + 1) * 36e5).toISOString() });
  });

test("first-commit-to-merge takes the last 200 merges by default, follows the cursor and gives the quartiles", () => {
  const { run, calls } = pager(hourly(241));
  const result = firstCommitToMerge(run);
  assert.deepEqual([result.merged, result.n, result.p25, result.median, result.p75], [200, 200, 1.75, 2.5, 3.25]);
  assert.ok(calls.every((args) => args.slice(0, 2).join(" ") === "api graphql" && /pullRequests\(states:MERGED,first:20,/.test(args[3])));
  assert.deepEqual(calls.map((args) => args.find((arg) => arg.startsWith("c="))), [undefined, ...Array.from({ length: 10 }, (_, i) => `c=${(i + 1) * 20}`)]);
});

test("--until with a bare date keeps that whole UTC day and with a time keeps up to that instant", () => {
  assert.equal(untilCut("2026-11-24"), Date.parse("2026-11-24T23:59:59.999Z"));
  assert.equal(untilCut("2026-11-24T23:52:55Z"), Date.parse("2026-11-24T23:52:55Z"));
  assert.equal(untilCut(undefined), Infinity);
  assert.throws(() => untilCut("yesterday"), RangeError);
  const prs = [pr(3, "2026-11-25T00:00:00Z"), pr(2, "2026-11-24T23:59:59Z"), pr(1, "2026-11-24T10:00:00Z")];
  assert.equal(firstCommitToMerge(pager(prs).run, { until: "2026-11-24" }).to, "2026-11-24T23:59:59Z");
  assert.equal(firstCommitToMerge(pager(prs).run, { until: "2026-11-24T23:59:58Z" }).to, "2026-11-24T10:00:00Z");
  assert.equal(firstCommitToMerge(pager(prs).run, {}).to, "2026-11-25T00:00:00Z");
  assert.equal(firstCommitToMerge(pager(prs).run, { until: "2026-11-24T23:59:59Z" }).to, "2026-11-24T23:59:59Z");
});

test("first-commit-to-merge keeps product-code PRs under the line limit and measures from the earliest commit or the opening", () => {
  const prs = [
    pr(5, "2026-11-20T12:00:00Z", { lines: 299, created: "2026-11-20T10:00:00Z", commits: ["2026-11-20T08:00:00Z"] }),
    pr(4, "2026-11-20T11:00:00Z", { lines: 300, created: "2026-11-20T10:00:00Z" }),
    pr(3, "2026-11-20T10:00:00Z", { paths: ["scripts/ci/x.mjs"], created: "2026-11-20T09:00:00Z" }),
    pr(2, "2026-11-20T09:00:00Z", { created: "2026-11-20T08:00:00Z", commits: ["2026-11-20T08:30:00Z"] }),
    pr(1, "2026-11-19T09:00:00Z", { created: "2026-11-19T08:00:00Z" }),
  ];
  const result = firstCommitToMerge(pager(prs).run, { count: 4 });
  assert.deepEqual([result.merged, result.n, result.median, result.from, result.to], [4, 2, 2.5, "2026-11-20T09:00:00Z", "2026-11-20T12:00:00Z"]);
  assert.equal(firstCommitToMerge(pager(prs).run, { count: 4, maxLines: 301 }).n, 3);
});

test("paging stops once the oldest updated PR of a page is older than the last kept merge", () => {
  const prs = Array.from({ length: 60 }, (_, i) => pr(100 - i, new Date(Date.parse("2026-11-24T00:00:00Z") - i * 36e5).toISOString()));
  const { run, calls } = pager(prs);
  assert.equal(firstCommitToMerge(run, { count: 20 }).merged, 20);
  assert.equal(calls.length, 2);
  const nineteen = pager(prs);
  assert.equal(firstCommitToMerge(nineteen.run, { count: 19 }).merged, 19);
  assert.equal(nineteen.calls.length, 1);
  const late = prs.map((item, i) => ({ ...item, updatedAt: i < 40 ? "2026-11-25T00:00:00Z" : item.updatedAt }));
  const slow = pager(late);
  firstCommitToMerge(slow.run, { count: 20 });
  assert.equal(slow.calls.length, 3);
});

test("classify sorts paths into tooling, product code, product docs, mixed and other", () => {
  assert.equal(classify(["core/src/a.rs", "docs/engineering/x.md"]), "product-code");
  assert.equal(classify(["docs/engineering/x.md", "README.md"]), "product-docs");
  assert.equal(classify(["scripts/ci/a.mjs", "docs/contributing/workflow.md", "AGENTS.md"]), "tooling");
  assert.equal(classify(["scripts/ci/a.mjs", "core/src/a.rs"]), "mixed");
  assert.equal(classify(["docs/README.md", "Cargo.toml"]), "other");
  assert.equal(classify(["core/README.md"]), "product-docs");
});

test("quantile interpolates between neighbours and has no value for an empty list", () => {
  assert.equal(quantile([4, 1, 3, 2], 0.5), 2.5);
  assert.equal(quantile([1, 2, 3, 4, 5], 0.25), 2);
  assert.equal(quantile([7], 0.75), 7);
  assert.equal(quantile([], 0.5), null);
});

test("cargo-minutes sums cargo seconds by branch over the merged PR of that branch", () => {
  const merged = [
    pr(30, "2026-11-24T12:00:00Z", { branch: "feature/issue-1-a" }),
    pr(20, "2026-11-23T12:00:00Z", { branch: "feature/issue-2-b" }),
    pr(10, "2026-11-22T12:00:00Z", { branch: "feature/issue-1-a" }),
    pr(5, "2026-11-01T12:00:00Z", { branch: "feature/issue-9-old" }),
  ];
  const entries = [
    { start: "2026-11-22T10:00:00.000Z", branch: "feature/issue-1-a", command: "cargo xtask preflight --merged", seconds: 600 },
    { start: "2026-11-24T10:00:00.000Z", branch: "feature/issue-1-a", command: "cargo xtask preflight --profile fast", seconds: 120 },
    { start: "2026-11-24T10:05:00.000Z", branch: "feature/issue-1-a", command: "git hook pre-commit", seconds: 999 },
    { start: "2026-11-23T10:00:00.000Z", branch: "feature/issue-2-b", command: "cargo xtask test core", seconds: 1800 },
    { start: "2026-11-23T10:00:00.000Z", branch: "feature/issue-3-open", command: "cargo xtask preflight", seconds: 900 },
    { start: "2026-11-23T10:00:00.000Z", branch: "HEAD", command: "cargo build", seconds: 900 },
    { start: "2026-11-23T10:00:00.000Z", branch: null, command: "cargo build", seconds: 900 },
    { start: "2026-11-23T10:00:00.000Z", branch: "feature/issue-2-b", command: "node scripts/x.mjs", seconds: 900 },
  ];
  const { run, calls } = pager(merged);
  const result = cargoMinutes(run, entries);
  assert.deepEqual(result, { from: "2026-11-22T12:00:00Z", to: "2026-11-24T12:00:00Z", n: 3, median: 10, mean: 2520 / 60 / 3, total: 42 });
  assert.ok(/headRefName/.test(calls[0][3]));
  assert.equal(render["cargo-minutes"](result), "cargo-minutes: merged 2026-11-22T12:00:00Z to 2026-11-24T12:00:00Z: PRs with a ledger line n=3 cargo minutes per PR median=10.00 mean=14.00 total=42.00");
});

test("cargo-minutes reads no GitHub page when the ledger holds no cargo command and stops paging before the first ledger line", () => {
  const prs = hourly(60);
  const { run, calls } = pager(prs);
  assert.deepEqual(cargoMinutes(run, [{ start: "2026-11-24T10:00:00Z", branch: "x", command: "git hook pre-commit", seconds: 3 }]), { from: "n/a", to: "n/a", n: 0, median: null, mean: null, total: 0 });
  assert.equal(calls.length, 0);
  const result = cargoMinutes(run, [{ start: "2026-11-24T05:00:00Z", branch: prs[0].headRefName, command: "cargo xtask preflight --merged", seconds: 3000 }]);
  assert.deepEqual([result.n, result.total], [1, 50]);
  assert.equal(calls.length, 1);
});

test("cargo-minutes skips a cargo line without seconds and counts a command that started at the merge instant", () => {
  const merged = [pr(30, "2026-11-24T12:00:00Z", { branch: "feature/issue-1-a" })];
  const entries = [
    { start: "2026-11-24T10:00:00.000Z", branch: "feature/issue-1-a", command: "cargo xtask preflight --merged" },
    { start: "2026-11-24T11:00:00.000Z", branch: "feature/issue-1-a", command: "cargo xtask preflight --merged", seconds: "60" },
    { start: "2026-11-24T12:00:00.000Z", branch: "feature/issue-1-a", command: "cargo xtask preflight --merged", seconds: 120 },
    { start: "2026-11-24T12:00:00.001Z", branch: "feature/issue-1-a", command: "cargo xtask preflight --merged", seconds: 600 },
  ];
  const result = cargoMinutes(pager(merged).run, entries);
  assert.deepEqual([result.n, result.total], [1, 2]);
});

test("cargo-minutes reads the next page while the oldest updated PR is as old as the first ledger line", () => {
  const start = "2026-11-24T10:00:00.000Z";
  const filler = Array.from({ length: 19 }, (_, i) => pr(200 - i, "2026-11-24T12:00:00Z", { branch: `feature/issue-${200 - i}-x` }));
  const edge = pr(100, "2026-11-24T09:00:00Z", { branch: "feature/issue-100-edge", updatedAt: start });
  const late = pr(99, start, { branch: "feature/issue-99-late" });
  const { run, calls } = pager([...filler, edge, late]);
  const result = cargoMinutes(run, [{ start, branch: "feature/issue-99-late", command: "cargo xtask preflight --merged", seconds: 60 }]);
  assert.equal(calls.length, 2);
  assert.deepEqual([result.n, result.total], [1, 1]);
});

test("cargo-minutes pages back to the earliest of two ledger lines that start on different days", () => {
  const filler = Array.from({ length: 18 }, (_, i) => pr(200 - i, "2026-11-22T12:00:00Z", { branch: `feature/issue-${200 - i}-x` }));
  const second = pr(150, "2026-11-22T10:00:00Z", { branch: "feature/issue-2-b" });
  const between = pr(140, "2026-11-21T07:00:00Z", { branch: "feature/issue-140-x" });
  const first = pr(130, "2026-11-20T05:00:00Z", { branch: "feature/issue-1-a" });
  const { run, calls } = pager([...filler, second, between, first]);
  const result = cargoMinutes(run, [
    { start: "2026-11-21T16:00:00.000Z", branch: "feature/issue-2-b", command: "cargo xtask preflight --merged", seconds: 120 },
    { start: "2026-11-20T01:00:00.000Z", branch: "feature/issue-1-a", command: "cargo xtask preflight --merged", seconds: 60 },
  ]);
  assert.equal(calls.length, 2);
  assert.deepEqual([result.n, result.total, result.from], [2, 3, "2026-11-20T05:00:00Z"]);
});

test("cargo-minutes ignores heavy-slot wait and release ledger lines", () => {
  const merged = [pr(30, "2026-11-24T12:00:00Z", { branch: "feature/issue-1-a" })];
  const waitOnly = [
    { start: "2026-11-24T10:00:00.000Z", end: "2026-11-24T10:01:00.000Z", branch: "feature/issue-1-a", command: "cargo xtask preflight --merged", lock: "wait", pid: 1, seconds: 60 },
    { start: "2026-11-24T10:01:00.000Z", end: "2026-11-24T10:03:00.000Z", branch: "feature/issue-1-a", command: "cargo xtask preflight --merged", lock: "release", pid: 1, key: "1:1", seconds: 120 },
  ];
  const empty = pager(merged);
  assert.deepEqual(cargoMinutes(empty.run, waitOnly), { from: "n/a", to: "n/a", n: 0, median: null, mean: null, total: 0 });
  assert.equal(empty.calls.length, 0);
  const result = cargoMinutes(pager(merged).run, [
    ...waitOnly,
    { start: "2026-11-24T10:01:00.000Z", branch: "feature/issue-1-a", command: "cargo xtask preflight --merged", lock: "acquire", pid: 1, key: "1:1" },
    { start: "2026-11-24T10:01:00.000Z", end: "2026-11-24T10:03:00.000Z", branch: "feature/issue-1-a", command: "cargo xtask preflight --merged", status: "exited", exit: 0, seconds: 120 },
  ]);
  assert.deepEqual([result.n, result.total], [1, 2]);
});

test("measure accepts --count 1 and keeps only the PR merged last", () => {
  const { run } = pager([pr(2, "2026-11-24T12:00:00Z"), pr(1, "2026-11-23T12:00:00Z")]);
  const result = measure("first-commit-to-merge", { count: "1" }, run);
  assert.deepEqual([result.merged, result.from, result.to], [1, "2026-11-24T12:00:00Z", "2026-11-24T12:00:00Z"]);
  assert.throws(() => measure("first-commit-to-merge", { count: "0" }, run), RangeError);
});

test("measure accepts --max-lines 1 and refuses 0, a bad --since and a bad --until next to --since", () => {
  const { run } = pager([pr(1, "2026-11-24T12:00:00Z", { lines: 0 })]);
  assert.equal(measure("first-commit-to-merge", { "max-lines": "1" }, run).n, 1);
  assert.throws(() => measure("first-commit-to-merge", { "max-lines": "0" }, run), RangeError);
  const never = () => assert.fail("gh must not be called");
  assert.throws(() => measure("regressions", { since: "yesterday" }, never), RangeError);
  assert.throws(() => measure("regressions", { since: "2026-11-01", until: "today" }, never), RangeError);
});

test("readLedger skips blank and broken lines", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "throughput-"));
  const file = path.join(dir, "iqleb-runs.jsonl");
  fs.writeFileSync(file, '{"seconds":1}\r\n\nnot json\n{"seconds":2}\n');
  assert.deepEqual(readLedger(file), [{ seconds: 1 }, { seconds: 2 }]);
  fs.rmSync(dir, { recursive: true });
});

test("regressions makes one GraphQL call with two issueCount aliases over the range", () => {
  const calls = [];
  const run = (args) => (calls.push(args), { status: 0, stdout: REGRESSIONS });
  const result = regressions(run, { since: "2026-10-26", until: "2026-11-24" });
  assert.deepEqual(result, { since: "2026-10-26", until: "2026-11-24", regressions: 0, merged: 726, per100: 0 });
  assert.equal(calls.length, 1);
  assert.match(calls[0][3], /regressions:search\(type:ISSUE,query:\$a,first:0\)\{issueCount\} merged:search\(type:ISSUE,query:\$b,first:0\)\{issueCount\}/);
  assert.deepEqual(calls[0].slice(4), ["-f", "a=repo:Iqleb/Iqleb is:issue label:regression created:2026-10-26..2026-11-24", "-f", "b=repo:Iqleb/Iqleb is:pr is:merged merged:2026-10-26..2026-11-24"]);
  const six = regressions(() => ({ status: 0, stdout: JSON.stringify({ data: { regressions: { issueCount: 6 }, merged: { issueCount: 200 } } }) }), { since: "a", until: "b" });
  assert.equal(render.regressions(six), "regressions: a to b: issues labelled regression=6 merged PRs=200 per 100 merged PRs=3.00");
  assert.equal(regressions(() => ({ status: 0, stdout: '{"data":{"regressions":{"issueCount":0},"merged":{"issueCount":0}}}' }), { since: "a", until: "b" }).per100, null);
});

test("regressions defaults to the 30 days ending today", () => {
  const calls = [];
  const run = (args) => (calls.push(args), { status: 0, stdout: REGRESSIONS });
  const result = measure("regressions", {}, run, Date.parse("2026-11-25T08:00:00Z"));
  assert.deepEqual([result.since, result.until], ["2026-10-27", "2026-11-25"]);
});

test("a failed gh call names gh and its message", () => {
  assert.throws(() => graphql(() => ({ status: 1, stdout: "", stderr: "HTTP 403\n" }), "q"), { message: "gh api graphql failed: HTTP 403" });
  assert.throws(() => graphql(() => ({ status: null, error: new Error("spawn gh ENOENT") }), "q"), /gh api graphql failed: spawn gh ENOENT/);
});

test("first-commit-to-merge renders range, PR count, n, median and quartiles", () => {
  assert.equal(
    render["first-commit-to-merge"]({ from: "a", to: "b", merged: 200, n: 68, maxLines: 300, median: 6.2, p25: 2, p75: null }),
    "first-commit-to-merge: merged a to b (200 PRs): product-code <300 lines n=68 hours median=6.20 p25=2.00 p75=n/a",
  );
});

function cli(args, env = {}) {
  const empty = fs.mkdtempSync(path.join(os.tmpdir(), "throughput-path-"));
  const result = spawnSync(process.execPath, [SCRIPT, ...args], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], env: { ...process.env, PATH: empty, Path: empty, ...env } });
  fs.rmSync(empty, { recursive: true });
  return result;
}

test("the command line refuses an unknown subcommand, a bad count and a missing ledger with exit 2", () => {
  assert.equal(cli(["speed"]).status, 2);
  assert.equal(cli(["regressions", "cargo-minutes"]).status, 2);
  assert.equal(cli(["first-commit-to-merge", "--count", "0"]).status, 2);
  assert.equal(cli(["first-commit-to-merge", "--max-lines", "0"]).status, 2);
  assert.equal(cli(["regressions", "--since", "yesterday"]).status, 2);
  const missing = cli(["cargo-minutes", "--ledger", path.join(os.tmpdir(), "no-such-ledger.jsonl")]);
  assert.equal(missing.status, 2);
  assert.match(missing.stderr, /no run ledger at /);
  assert.match(cli(["--help"]).stdout, /^usage: node scripts\/ci\/throughput-numbers\.mjs/);
});

test("the command line exits 1 when gh is missing and still prints every number it can with no subcommand", () => {
  const one = cli(["regressions"]);
  assert.equal(one.status, 1);
  assert.match(one.stderr, /^gh api graphql failed: /);
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "throughput-"));
  const ledger = path.join(dir, "iqleb-runs.jsonl");
  fs.writeFileSync(ledger, `${JSON.stringify({ start: "2026-11-24T10:00:00Z", branch: "b", command: "git hook pre-commit", seconds: 3 })}\n`);
  const all = cli(["--ledger", ledger]);
  fs.rmSync(dir, { recursive: true });
  assert.equal(all.status, 1);
  const lines = all.stdout.trim().split("\n");
  assert.equal(lines[0], "cargo-minutes: merged n/a to n/a: PRs with a ledger line n=0 cargo minutes per PR median=n/a mean=n/a total=0.00");
  assert.match(lines[1], /^first-commit-to-merge: gh api graphql failed: /);
  assert.match(lines[2], /^regressions: gh api graphql failed: /);
});
