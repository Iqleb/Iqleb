import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { test } from "node:test";
import { buildFixture, childEnv, compare, isPreflight, main, peakConcurrency, runBenchmark, summarise, treeState, waitAccount } from "./bench-merge.mjs";

const ROOT = path.resolve(import.meta.dirname, "..");

function scratch(t) {
  const dir = mkdtempSync(path.join(tmpdir(), "bench-merge-test-"));
  t.after(() => rmSync(dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 }));
  return dir;
}

function stubTree(t, suitesExit) {
  const tree = scratch(t);
  const env = childEnv(tree, { GIT_CONFIG_NOSYSTEM: "1", GIT_AUTHOR_NAME: "a", GIT_AUTHOR_EMAIL: "a@b", GIT_COMMITTER_NAME: "a", GIT_COMMITTER_EMAIL: "a@b" });
  mkdirSync(path.join(tree, "scripts", "ci"), { recursive: true });
  const stub = (name, source) => writeFileSync(path.join(tree, "scripts", "ci", `${name}.mjs`), source);
  stub("classify-changes", "export const classify = () => ({ rust: false, frontend: false, rust_packages: [] });\n");
  stub("change-impact", "export const plan = () => ({ selected: [] });\n");
  stub(
    "node-suites",
    `export const selectNodeSuites = () => ({ mode: "selected", suites: ["one"], skipped: ["two"] });
if (process.argv.includes("--run")) {
  console.log(JSON.stringify({ ran: 1, failed: ${suitesExit ? '["one"]' : "[]"} }));
  process.exitCode = ${suitesExit};
}
`,
  );
  for (const args of [["init", "--quiet"], ["add", "-A"], ["commit", "--quiet", "-m", "stub"]]) execFileSync("git", args, { cwd: tree, env, stdio: "ignore" });
  return tree;
}

test("two sessions merge pinned disjoint and overlapping heads through the real merge-batch", { timeout: 180_000 }, async () => {
  const report = await runBenchmark({ tree: ROOT, repeat: 1, checkMs: 50, only: ["disjoint", "overlap"] });
  const [disjoint, overlap] = [report.workloads.disjoint, report.workloads.overlap];
  for (const workload of [disjoint, overlap]) {
    assert.equal(workload.failed_samples, 0, workload.samples[0].error);
    assert.match(workload.evidence, /^simulated-check/);
    assert.equal(workload.samples[0].fixture_merged, 2);
  }
  assert.equal(disjoint.samples[0].regates, 0);
  assert.equal(disjoint.samples[0].checks_run, 2);
  assert.equal(overlap.samples[0].regates, 1);
  assert.equal(overlap.samples[0].checks_run, 3);
  assert.equal(report.verified_throughput, null);
  for (const { samples } of [disjoint, overlap]) {
    assert.ok(samples[0].prepare_s > 0);
    const { queue_s, slot_waits, busy_retries } = samples[0];
    assert.ok(Number.isFinite(queue_s) && queue_s >= 0);
    if (slot_waits > 0 || busy_retries > 0) assert.ok(queue_s > 0);
  }
});

test("a fixture that differs from its pin is refused", (t) => {
  const env = childEnv(scratch(t), { GIT_CONFIG_NOSYSTEM: "1", GIT_CONFIG_GLOBAL: path.join(ROOT, "no-such-config"), GIT_AUTHOR_NAME: "other", GIT_AUTHOR_EMAIL: "a@b", GIT_COMMITTER_NAME: "other", GIT_COMMITTER_EMAIL: "a@b" });
  assert.throws(() => buildFixture(scratch(t), "disjoint", env), /is not the pinned one/);
});

test("a selector replay reports the selection and leaves unrun checks missing", async (t) => {
  const report = await runBenchmark({ tree: stubTree(t, 0), repeat: 2, only: ["prose"] });
  const { evidence, samples, summary } = report.workloads.prose;
  assert.match(evidence, /^selection-only/);
  assert.equal(samples[0].selection.node_selected, 1);
  assert.equal(samples[0].selection.node_total, 2);
  assert.equal("suites_ran" in samples[0], false);
  assert.equal("suites_ran" in summary, false);
  assert.equal(summary.wall_s.n, 2);
});

test("real suite checks are labelled and two failures stop a workload", async (t) => {
  const passed = await runBenchmark({ tree: stubTree(t, 0), repeat: 1, checks: true, only: ["rust"] });
  assert.match(passed.workloads.rust.evidence, /^real-node-suites/);
  assert.equal(passed.workloads.rust.samples[0].suites_ran, 1);
  const failed = await runBenchmark({ tree: stubTree(t, 1), repeat: 5, checks: true, only: ["rust"] });
  const { samples, failed_samples, stopped_early, summary } = failed.workloads.rust;
  assert.equal(samples.length, 2);
  assert.equal(failed_samples, 2);
  assert.equal(stopped_early, true);
  assert.match(samples[0].error, /failed suites: one/);
  assert.deepEqual(summary, {});
});

test("a summary skips failed samples and keeps a missing value missing", () => {
  const summary = summarise([
    { ok: true, wall_s: 1, queue_s: null },
    { ok: true, wall_s: 3, queue_s: null },
    { ok: false, wall_s: 100, queue_s: 5 },
  ]);
  assert.deepEqual(summary, { wall_s: { median: 2, min: 1, max: 3, n: 2 }, queue_s: null });
});

const fake = (over = {}) => ({
  schema: 1,
  harness: "h",
  label: "x",
  host: { cpus: 1 },
  tree: { head: "0123456789abcdef", dirty: false },
  sample: { check_ms: 1, checks: false, batch_env: {} },
  workloads: { prose: { evidence: "selection-only", failed_samples: 0, samples: [], summary: { wall_s: { median: 2 }, queue_s: null } } },
  ...over,
});

test("a comparison prints missing instead of zero and refuses unlike conditions", () => {
  const same = compare(fake(), fake({ workloads: {} }));
  assert.equal(same.comparable, true);
  assert.ok(same.lines.includes("  wall_s: 2 -> missing"));
  assert.ok(same.lines.includes("  queue_s: missing -> missing"));
  assert.ok(same.lines.includes("  failed samples: 0 -> missing"));
  const unlike = compare(fake(), fake({ host: { cpus: 2 }, sample: { check_ms: 2, checks: false, batch_env: {} } }));
  assert.equal(unlike.comparable, false);
  assert.match(unlike.lines[0], /host, check_ms/);
});

test("peak concurrency counts only overlapping checks", () => {
  assert.equal(peakConcurrency([[0, 10], [10, 20]]), 1);
  assert.equal(peakConcurrency([[0, 10], [5, 20]]), 2);
  assert.equal(peakConcurrency([]), 0);
});

function clocked() {
  let time = 0;
  let step = 0;
  const account = waitAccount({ now: () => time, delay: async () => void (time += step) });
  return {
    account,
    work: (ms) => (time += ms),
    wait: (ms) => {
      step = ms;
      return account.pause();
    },
  };
}

test("every pause is queue time and only active time before admission is preparation", async () => {
  const { account, work, wait } = clocked();
  const log = { gate_queue_s: null, merge_queue_s: null, prepare_s: null };
  account.begin();
  work(125);
  await wait(250);
  account.settle({}, "discarded");
  account.begin();
  await wait(500);
  work(2000);
  await wait(1000);
  work(250);
  account.admit();
  work(4000);
  account.admit();
  account.settle(log, "gate_queue_s");
  assert.deepEqual(log, { gate_queue_s: 1.5, merge_queue_s: null, prepare_s: 2.25 });

  account.begin();
  work(125);
  await wait(250);
  await wait(500);
  account.begin();
  await wait(2000);
  work(375);
  account.admit();
  work(125);
  await wait(4000);
  account.settle(log, "merge_queue_s");
  assert.deepEqual(log, { gate_queue_s: 1.5, merge_queue_s: 6.75, prepare_s: 2.625 });

  account.begin();
  work(8000);
  await wait(250);
  account.settle(log, "gate_queue_s");
  assert.deepEqual(log, { gate_queue_s: 1.75, merge_queue_s: 6.75, prepare_s: 2.625 });
});

test("only the plain preflight and the held one of the tree count as a check", (t) => {
  const check = ["cargo", "xtask", "preflight", "--merged"];
  const watcher = path.join(ROOT, "scripts", "watch-command.mjs");
  const held = (script, flags = ["--hold", "--name", "merge-batch", "--"]) => [script, ...flags, ...check];
  assert.equal(isPreflight(ROOT, "cargo", check.slice(1)), true);
  assert.equal(isPreflight(ROOT, process.execPath, held(watcher)), true);
  assert.equal(isPreflight(ROOT, process.execPath, held(path.join(scratch(t), "watch-command.mjs"))), false);
  assert.equal(isPreflight(ROOT, process.execPath, held(watcher, ["--name", "merge-batch", "--"])), false);
  assert.equal(isPreflight(ROOT, "cargo", ["test", "preflight"]), false);
});

test("the tree hash follows the bytes of an untracked file", (t) => {
  const tree = stubTree(t, 0);
  writeFileSync(path.join(tree, "new.mjs"), "one");
  const first = treeState(tree);
  writeFileSync(path.join(tree, "new.mjs"), "two");
  assert.notEqual(treeState(tree).change_hash, first.change_hash);
});

test("a benchmark inside a benchmark passes its Node usage to the outer one", async (t) => {
  const outer = scratch(t);
  const before = process.env.IQLEB_BENCH_USAGE_DIR;
  process.env.IQLEB_BENCH_USAGE_DIR = outer;
  t.after(() => (before === undefined ? delete process.env.IQLEB_BENCH_USAGE_DIR : (process.env.IQLEB_BENCH_USAGE_DIR = before)));
  await runBenchmark({ tree: stubTree(t, 0), repeat: 1, only: ["rust"] });
  assert.ok(readdirSync(outer).length > 0);
});

test("wrong arguments print the usage and exit 2", async () => {
  const lines = [];
  assert.equal(await main(["run", "--repeat", "0"], (line) => lines.push(line)), 2);
  assert.equal(await main(["nothing"], (line) => lines.push(line)), 2);
  assert.match(lines[0], /^usage:/);
});
