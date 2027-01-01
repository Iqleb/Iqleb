#!/usr/bin/env node
import { execFileSync, spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, realpathSync, rmSync, statSync, statfsSync, writeFileSync } from "node:fs";
import { arch, cpus, freemem, tmpdir, totalmem } from "node:os";
import path from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";

const USAGE = `usage: node scripts/bench-merge.mjs run [--tree <dir>] [--label <text>] [--repeat <n>] [--check-ms <n>] [--headroom real|synthetic] [--checks] [--only <id,...>] [--out <file>]
       node scripts/bench-merge.mjs compare <before.json> <after.json>
run      replays fixed workloads against the selectors and merge-batch.mjs of --tree, offline, in a temporary folder
--headroom synthetic tells a tree that pools checkouts that disk, memory and processors are plentiful (default real)
--checks also runs the selected Node suites of each selector workload, for real
compare  prints both reports side by side; a missing measurement stays missing
Exit 0 done, 1 a workload failed or the reports are not comparable, 2 usage.`;

const SELECTOR_WORKLOADS = {
  prose: ["docs/contributing/workflow/developer-commands.md"],
  frontend: ["src/App.tsx"],
  rust: ["core/src/read/csv.rs"],
  "shared-tooling": ["scripts/ci/classify-changes.mjs"],
};

const MERGE_WORKLOADS = {
  disjoint: {
    files: [["a.txt"], ["b.txt"]],
    pins: ["f0443053", "e63a5f98", "1c54ee69"],
  },
  overlap: {
    files: [["shared.txt", 0], ["shared.txt", 1]],
    pins: ["f0443053", "163be70a", "ff32abdd"],
  },
};

const NOT_MEASURED = [
  "Rust preflight step and test selection (compiled xtask; no build is made)",
  "cargo, pnpm, frontend and GUI checks",
  "GitHub reads, pushes and the real merge lock",
  "CPU and peak memory of git and other non-Node children, except inside the host-wide figures",
  "CPU and memory of Node processes that are killed or start with a replaced environment: node_* figures are partial",
  "the machine-wide heavy slot of watch-command --hold: simulated checks may overlap more than real ones",
  "waits inside the tree that do not go through its pause, such as a blocked git command",
];

const HARNESS = fileUrlHash();
const USAGE_DIR = "IQLEB_BENCH_USAGE_DIR";
const TIMEOUT_MS = 10 * 60_000;
const BUSY = /is using the batch worktree|no batch worktree|merge lock is not ours|cannot lock ref/;

if (process.env[USAGE_DIR]) {
  process.on("exit", () => {
    const { userCPUTime, systemCPUTime, maxRSS } = process.resourceUsage();
    try {
      writeFileSync(path.join(process.env[USAGE_DIR], `${process.pid}-${Math.round(performance.timeOrigin)}.json`), JSON.stringify({ cpu_s: (userCPUTime + systemCPUTime) / 1e6, rss: maxRSS * 1024 }));
    } catch {}
  });
}

function fileUrlHash() {
  return createHash("sha256").update(readFileSync(import.meta.filename, "utf8").replaceAll("\r\n", "\n")).digest("hex").slice(0, 16);
}

const hostCpuSeconds = () => cpus().reduce((sum, { times }) => sum + times.user + times.sys + times.nice + times.irq, 0) / 1000;
const freeDisk = (dir) => {
  const { bavail, bsize } = statfsSync(dir);
  return bavail * bsize;
};

function folderBytes(dir) {
  return readdirSync(dir, { withFileTypes: true }).reduce((sum, entry) => {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) return sum + folderBytes(full);
    return sum + (entry.isFile() ? statSync(full).size : 0);
  }, 0);
}

function child(args, { cwd, env, input = "" }) {
  return new Promise((done) => {
    const started = spawn(process.execPath, args, { cwd, env, stdio: ["pipe", "pipe", "pipe"], timeout: TIMEOUT_MS });
    let out = "";
    let err = "";
    started.stdout.on("data", (chunk) => (out += chunk));
    started.stderr.on("data", (chunk) => (err = (err + chunk).slice(-4000)));
    started.stdin.on("error", () => {});
    started.stdin.end(input);
    started.on("error", (error) => done({ status: 1, out, err: error.message }));
    started.on("close", (status) => done({ status: status ?? 1, out, err }));
  });
}

export function childEnv(scratch, extra = {}) {
  const env = Object.fromEntries(Object.entries(process.env).filter(([name]) => !/^(GIT_|NODE_TEST_CONTEXT$|IQLEB_HEAVY_HELD$|IQLEB_BATCH_DIR$|CODEX_SESSION_ID$|CLAUDE_CODE_SESSION_ID$)/.test(name)));
  return { ...env, TMP: scratch, TEMP: scratch, TMPDIR: scratch, ...extra };
}

async function measured(work) {
  const outer = process.env[USAGE_DIR];
  const scratch = mkdtempSync(path.join(tmpdir(), "iqbench-"));
  const usage = path.join(scratch, "usage");
  mkdirSync(usage);
  const start = { memory: freemem(), disk: freeDisk(scratch), cpu: hostCpuSeconds(), at: performance.now() };
  let memory = start.memory;
  let disk = start.disk;
  const sample = () => {
    memory = Math.min(memory, freemem());
    disk = Math.min(disk, freeDisk(scratch));
  };
  const timer = setInterval(sample, 200);
  try {
    const hook = { [USAGE_DIR]: usage, NODE_OPTIONS: `${process.env.NODE_OPTIONS ?? ""} --import=${pathToFileURL(import.meta.filename)}`.trim() };
    let result;
    try {
      result = await work(scratch, childEnv(scratch, hook));
    } catch (error) {
      result = { ok: false, error: error.message.slice(-2000) };
    }
    sample();
    const wall = (performance.now() - start.at) / 1000;
    const names = readdirSync(usage);
    if (outer) for (const name of names) copyFileSync(path.join(usage, name), path.join(outer, name));
    const used = names.map((name) => JSON.parse(readFileSync(path.join(usage, name), "utf8")));
    return {
      ...result,
      wall_s: wall,
      node_cpu_partial_s: used.length ? used.reduce((sum, one) => sum + one.cpu_s, 0) : null,
      node_peak_rss_partial_bytes: used.length ? Math.max(...used.map((one) => one.rss)) : null,
      host_cpu_s: hostCpuSeconds() - start.cpu,
      host_memory_peak_bytes: start.memory - memory,
      host_disk_peak_bytes: start.disk - disk,
      scratch_bytes: folderBytes(scratch),
    };
  } finally {
    clearInterval(timer);
    rmSync(scratch, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
  }
}

async function selectorSample(tree, paths, checks) {
  return measured(async (scratch, env) => {
    const selected = await child([import.meta.filename, "select", tree, JSON.stringify(paths)], { cwd: tree, env });
    if (selected.status !== 0) return { ok: false, error: selected.err };
    const selection = JSON.parse(selected.out);
    if (!checks) return { ok: true, selection };
    const run = await child([path.join(tree, "scripts/ci/node-suites.mjs"), "--run", "selected", "--json"], { cwd: tree, env, input: `${paths.join("\n")}\n` });
    let report;
    try {
      report = JSON.parse(run.out.trim().split("\n").at(-1));
    } catch {
      return { ok: false, selection, error: run.err || run.out.slice(-2000) };
    }
    const suites_failed = report.failed;
    return { ok: run.status === 0, selection, suites_ran: report.ran, suites_failed, error: run.status === 0 ? undefined : `failed suites: ${suites_failed.join(", ")}` };
  });
}

async function select(tree, paths) {
  const load = (file) => import(pathToFileURL(path.join(tree, file)).href);
  const [suites, classifier, impact] = await Promise.all([load("scripts/ci/node-suites.mjs"), load("scripts/ci/classify-changes.mjs"), load("scripts/ci/change-impact.mjs")]);
  const node = suites.selectNodeSuites(paths);
  const routes = classifier.classify(paths);
  const plan = impact.plan(paths, { selectNodeSuites: () => node.mode });
  return {
    node_mode: node.mode,
    node_selected: node.suites.length,
    node_total: node.suites.length + node.skipped.length,
    node_suites: node.suites,
    rust: routes.rust,
    frontend: routes.frontend,
    rust_packages: routes.rust_packages,
    shadow_steps: plan.selected.map(({ step }) => step),
  };
}

export function buildFixture(root, name, env) {
  const { files, pins } = MERGE_WORKLOADS[name];
  const seed = path.join(root, "seed");
  const origin = path.join(root, "origin.git");
  const clone = path.join(root, "clone");
  const fixed = { ...env, GIT_AUTHOR_DATE: "2026-01-01T00:00:00Z", GIT_COMMITTER_DATE: "2026-01-01T00:00:00Z" };
  const git = (cwd, ...args) => execFileSync("git", args, { cwd, env: fixed, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim();
  const commit = (message) => {
    git(seed, "add", "-A");
    git(seed, "commit", "--quiet", "-m", message);
    return git(seed, "rev-parse", "HEAD");
  };
  const lines = Array.from({ length: 20 }, (_, index) => `line ${index}`);
  const write = (file, content) => writeFileSync(path.join(seed, file), `${content.join("\n")}\n`);
  git(root, "init", "--quiet", "--initial-branch=main", seed);
  for (const file of ["a.txt", "b.txt", "shared.txt"]) write(file, lines);
  write(".gitignore", [".claude/"]);
  const base = commit("base");
  const heads = files.map(([file, hunk], index) => {
    git(seed, "checkout", "--quiet", "-B", `pr${index + 1}`, base);
    const changed = [...lines];
    changed[hunk ? 19 : 0] = `changed by ${index + 1}`;
    write(file, changed);
    return commit(`pr ${index + 1}`);
  });
  const found = [base, ...heads].map((sha) => sha.slice(0, 8));
  if (found.join() !== pins.join()) throw new Error(`fixture ${name} is not the pinned one: ${found.join(" ")}`);
  git(root, "clone", "--quiet", "--bare", seed, origin);
  heads.forEach((sha, index) => git(origin, "update-ref", `refs/pull/${index + 1}/head`, sha));
  git(root, "clone", "--quiet", origin, clone);
  return { origin, clone, heads, git };
}

export function isPreflight(tree, command, args) {
  let call = [command, ...args];
  const [script, ...rest] = args;
  if (command === process.execPath && rest.slice(0, 4).join(" ") === "--hold --name merge-batch --") {
    const watcher = path.join(tree, "scripts/watch-command.mjs");
    if (existsSync(script) && existsSync(watcher) && realpathSync.native(script) === realpathSync.native(watcher)) call = rest.slice(4);
  }
  return call.slice(0, 3).join(" ") === "cargo xtask preflight";
}

export function waitAccount({ now = () => performance.now(), delay = () => sleep(100) } = {}) {
  let waited = 0;
  let started;
  let waitedAtStart;
  let admitted;
  return {
    async pause() {
      const from = now();
      await delay();
      waited += (now() - from) / 1000;
    },
    begin() {
      started = now();
      waitedAtStart = waited;
      admitted = undefined;
    },
    admit() {
      admitted ??= { at: now(), waited };
    },
    settle(log, queue) {
      log[queue] = (log[queue] ?? 0) + waited;
      if (admitted !== undefined) log.prepare_s = (log.prepare_s ?? 0) + Math.max(0, (admitted.at - started) / 1000 - (admitted.waited - waitedAtStart));
      waited = 0;
    },
  };
}

async function session({ tree, clone, pr, sha, checkMs, sync, headroom }) {
  const tool = await import(pathToFileURL(path.join(tree, "scripts/merge-batch.mjs")).href);
  const id = process.env.CLAUDE_CODE_SESSION_ID;
  const lockFile = path.join(sync, "merge.lock");
  const log = { gate_queue_s: null, merge_queue_s: null, prepare_s: null, slot_waits: 0, last_slot_refusal: null, headroom_readings: [], busy_retries: 0, regates: 0, failures: [], checks: [], merged: false };
  let output = [];
  const account = waitAccount();
  const deps = {
    cwd: clone,
    platform: "linux",
    print: (line) => {
      output.push(line);
      if (!line.startsWith("QUEUE ")) return;
      log.slot_waits += 1;
      log.last_slot_refusal = line.slice(-500);
    },
    gh: () => ({ ok: true, out: "open main" }),
    pause: account.pause,
    lock: ([action]) => {
      if (action === "release") {
        if (existsSync(lockFile) && readFileSync(lockFile, "utf8") === id) rmSync(lockFile);
        return 0;
      }
      try {
        writeFileSync(lockFile, id, { flag: "wx" });
      } catch (error) {
        if (error.code !== "EEXIST") throw error;
        return 4;
      }
      account.admit();
      return 0;
    },
    run: async (command, args) => {
      if (isPreflight(tree, command, args)) {
        const from = Date.now();
        await sleep(checkMs);
        log.checks.push([from, Date.now()]);
        return { status: 0, out: "" };
      }
      if (!args.includes("install")) return { status: 1, out: "the benchmark runs no other command" };
      account.admit();
      return { status: 0, out: "" };
    },
  };
  if (headroom === "synthetic") deps.headroom = async () => ({ diskGib: 1024, memoryGib: 1024, idleCpus: 64 });
  else if (tool.headroom) {
    deps.headroom = async (dir) => {
      const found = await tool.headroom(dir);
      log.headroom_readings.push(found);
      return found;
    };
  }
  const step = async (args, queue) => {
    const asked = Date.now();
    for (;;) {
      account.begin();
      output = [];
      let code;
      try {
        code = await tool.main(args, deps);
      } catch (error) {
        output.push(error.message);
        code = 1;
      }
      if (code === 0 || code === 3) {
        account.settle(log, queue);
        return code;
      }
      const why = output.join("\n");
      if (BUSY.test(why) && Date.now() - asked < TIMEOUT_MS / 2) {
        log.busy_retries += 1;
        await account.pause();
        continue;
      }
      log.failures.push(`${args[0]} exit ${code}: ${why.slice(-500)}`);
      if (log.failures.length >= 2) return code;
    }
  };
  const gate = () => step(["gate", `${pr}@${sha}`], "gate_queue_s");
  if ((await gate()) === 0) {
    writeFileSync(path.join(sync, `gated-${pr}`), "");
    const deadline = Date.now() + 60_000;
    while (!(existsSync(path.join(sync, "gated-1")) && existsSync(path.join(sync, "gated-2")))) {
      if (Date.now() > deadline) throw new Error("the other session never passed its gate");
      await sleep(50);
    }
    for (;;) {
      const code = await step(["merge", "--no-sweep"], "merge_queue_s");
      if (code === 0) log.merged = true;
      if (code !== 3 || log.regates >= 2) break;
      log.regates += 1;
      if ((await gate()) !== 0) break;
    }
  }
  return log;
}

export function peakConcurrency(intervals) {
  const events = intervals.flatMap(([from, to]) => [[from, 1], [to, -1]]).sort((left, right) => left[0] - right[0] || left[1] - right[1]);
  let open = 0;
  return events.reduce((peak, [, change]) => Math.max(peak, (open += change)), 0);
}

async function mergeSample(tree, name, checkMs, headroom) {
  return measured(async (scratch, env) => {
    const config = path.join(scratch, "gitconfig");
    writeFileSync(config, "[user]\n\tname = bench\n\temail = bench@example.invalid\n[core]\n\tautocrlf = false\n[commit]\n\tgpgsign = false\n");
    const isolated = { ...env, GIT_CONFIG_GLOBAL: config, GIT_CONFIG_NOSYSTEM: "1" };
    const fixture = buildFixture(scratch, name, isolated);
    const sync = path.join(scratch, "sync");
    mkdirSync(sync);
    const from = performance.now();
    const runs = await Promise.all(
      fixture.heads.map(async (sha, index) => {
        const options = JSON.stringify({ tree, clone: fixture.clone, pr: index + 1, sha, checkMs, sync, headroom });
        const run = await child([import.meta.filename, "session", options], { cwd: fixture.clone, env: { ...isolated, CLAUDE_CODE_SESSION_ID: `bench-${index + 1}` } });
        if (run.status !== 0) return { merged: false, failures: [run.err], checks: [], headroom_readings: [], busy_retries: null, slot_waits: null, regates: null, gate_queue_s: null, merge_queue_s: null, prepare_s: null };
        return JSON.parse(run.out);
      }),
    );
    const scenario = (performance.now() - from) / 1000;
    const merged = fixture.heads.filter((sha, index) => {
      if (!runs[index].merged) return false;
      try {
        fixture.git(fixture.origin, "merge-base", "--is-ancestor", sha, "main");
        return true;
      } catch {
        return false;
      }
    }).length;
    const sum = (key) => (runs.some((run) => run[key] === null) ? null : runs.reduce((total, run) => total + run[key], 0));
    const failures = runs.flatMap((run) => run.failures);
    return {
      ok: merged === fixture.heads.length,
      error: merged === fixture.heads.length ? undefined : failures.join("\n") || "not every head reached the fixture main",
      scenario_s: scenario,
      queue_s: sum("gate_queue_s") === null || sum("merge_queue_s") === null ? null : sum("gate_queue_s") + sum("merge_queue_s"),
      prepare_s: sum("prepare_s"),
      slot_waits: sum("slot_waits"),
      slot_refusals: runs.map((run) => run.last_slot_refusal).filter(Boolean),
      headroom_readings: runs.flatMap((run) => run.headroom_readings ?? []),
      busy_retries: sum("busy_retries"),
      regates: sum("regates"),
      failed_attempts: failures.length,
      checks_run: runs.reduce((total, run) => total + run.checks.length, 0),
      max_concurrent_checks: peakConcurrency(runs.flatMap((run) => run.checks)),
      fixture_merged: merged,
      fixture_closures_per_hour: (merged / scenario) * 3600,
    };
  });
}

export function summarise(samples) {
  const good = samples.filter((sample) => sample.ok);
  const keys = [...new Set(good.flatMap((sample) => Object.keys(sample).filter((key) => typeof sample[key] === "number" || sample[key] === null)))];
  return Object.fromEntries(
    keys.map((key) => {
      const values = good.map((sample) => sample[key]).filter((value) => typeof value === "number").sort((left, right) => left - right);
      if (!values.length) return [key, null];
      const middle = Math.floor(values.length / 2);
      const median = values.length % 2 ? values[middle] : (values[middle - 1] + values[middle]) / 2;
      return [key, { median, min: values[0], max: values.at(-1), n: values.length }];
    }),
  );
}

export function treeState(tree) {
  const git = (...args) => execFileSync("git", args, { cwd: tree, maxBuffer: 1 << 29, stdio: ["ignore", "pipe", "pipe"] });
  const hash = createHash("sha256").update(git("diff", "--binary", "HEAD"));
  for (const file of git("ls-files", "--others", "--exclude-standard", "-z").toString().split("\0").filter(Boolean)) {
    const bytes = readFileSync(path.join(tree, file));
    hash.update(`\0${file}\0${bytes.length}\0`).update(bytes);
  }
  return { head: git("rev-parse", "HEAD").toString().trim(), dirty: git("status", "--porcelain").length > 0, change_hash: hash.digest("hex").slice(0, 16) };
}

function conditions(tree, options) {
  const git = (...args) => execFileSync("git", args, { cwd: tree, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim();
  return {
    tree: treeState(tree),
    host: { platform: process.platform, arch: arch(), cpu: cpus()[0]?.model.trim(), cpus: cpus().length, memory_bytes: totalmem(), node: process.version, git: git("--version") },
    sample: {
      ...options,
      at: new Date().toISOString(),
      free_memory_bytes: freemem(),
      free_disk_bytes: freeDisk(tmpdir()),
      batch_env: Object.fromEntries(Object.entries(process.env).filter(([name]) => name.startsWith("IQLEB_BATCH_") && name !== "IQLEB_BATCH_DIR")),
      cache: "new processes and fixtures per sample; the OS file cache is neither flushed nor controlled; no cargo or pnpm cache is used",
      other_load: "not controlled",
    },
  };
}

export async function runBenchmark({ tree, label = "unnamed", repeat = 3, checkMs = 2000, headroom = "real", checks = false, only, log = () => {} }) {
  const known = [...Object.keys(SELECTOR_WORKLOADS), ...Object.keys(MERGE_WORKLOADS)];
  const unknown = (only ?? []).filter((id) => !known.includes(id));
  if (unknown.length) throw new Error(`unknown workload ${unknown.join(", ")}; known: ${known.join(", ")}`);
  const started = conditions(tree, { repeat, check_ms: checkMs, headroom, checks });
  const workloads = {};
  for (const id of only ?? known) {
    const merge = id in MERGE_WORKLOADS;
    const evidence = merge ? "simulated-check: real merge-batch.mjs and local git, no preflight" : checks ? "real-node-suites: selection plus the selected Node suites; nothing else ran" : "selection-only: no check ran";
    const samples = [];
    while (samples.length < repeat && samples.filter((sample) => !sample.ok).length < 2) {
      const sample = merge ? await mergeSample(tree, id, checkMs, headroom) : await selectorSample(tree, SELECTOR_WORKLOADS[id], checks);
      samples.push(sample);
      log(`${id} ${samples.length}/${repeat}: ${sample.ok ? "ok" : "FAILED"} ${sample.wall_s.toFixed(1)}s`);
    }
    const failed = samples.filter((sample) => !sample.ok).length;
    workloads[id] = { evidence, paths: SELECTOR_WORKLOADS[id], failed_samples: failed, stopped_early: samples.length < repeat, samples, summary: summarise(samples) };
  }
  started.tree.changed_during_run = JSON.stringify(treeState(tree)) !== JSON.stringify(started.tree);
  return { schema: 1, label, harness: HARNESS, ...started, not_measured: NOT_MEASURED, verified_throughput: null, workloads };
}

const show = (value) => (value === null || value === undefined ? "missing" : Number.isInteger(value) ? String(value) : value.toFixed(2));

export function compare(before, after) {
  const differs = [];
  if (before.schema !== after.schema || before.harness !== after.harness) differs.push("harness");
  if (JSON.stringify(before.host) !== JSON.stringify(after.host)) differs.push("host");
  if (before.tree.changed_during_run || after.tree.changed_during_run) differs.push("a tree that changed during its run");
  for (const key of ["check_ms", "headroom", "checks"]) if (before.sample[key] !== after.sample[key]) differs.push(key);
  if (JSON.stringify(before.sample.batch_env) !== JSON.stringify(after.sample.batch_env)) differs.push("batch_env");
  if (differs.length) return { comparable: false, lines: [`NOT COMPARABLE: ${differs.join(", ")} differ or are unusable`] };
  const lines = [`before ${before.label} ${before.tree.head.slice(0, 10)}${before.tree.dirty ? "+dirty" : ""}, after ${after.label} ${after.tree.head.slice(0, 10)}${after.tree.dirty ? "+dirty" : ""}`];
  for (const id of new Set([...Object.keys(before.workloads), ...Object.keys(after.workloads)])) {
    const [left, right] = [before.workloads[id], after.workloads[id]];
    lines.push(`${id}: ${left?.evidence ?? right.evidence}`);
    lines.push(`  failed samples: ${left?.failed_samples ?? "missing"} -> ${right?.failed_samples ?? "missing"}`);
    for (const key of new Set([...Object.keys(left?.summary ?? {}), ...Object.keys(right?.summary ?? {})])) {
      lines.push(`  ${key}: ${show(left?.summary[key]?.median)} -> ${show(right?.summary[key]?.median)}`);
    }
    const chosen = (workload) => workload?.samples.find((sample) => sample.selection)?.selection;
    const [was, now] = [chosen(left), chosen(right)];
    if (was || now) lines.push(`  node suites selected: ${was ? `${was.node_selected}/${was.node_total}` : "missing"} -> ${now ? `${now.node_selected}/${now.node_total}` : "missing"}`);
    if (was && now) {
      const dropped = was.node_suites.filter((suite) => !now.node_suites.includes(suite));
      const added = now.node_suites.filter((suite) => !was.node_suites.includes(suite));
      if (dropped.length) lines.push(`  suites no longer selected: ${dropped.join(", ")}`);
      if (added.length) lines.push(`  suites newly selected: ${added.join(", ")}`);
    }
  }
  return { comparable: true, lines };
}

export async function main([command, ...args], print = console.log) {
  if (command === "select") {
    print(JSON.stringify(await select(args[0], JSON.parse(args[1]))));
    return 0;
  }
  if (command === "session") {
    print(JSON.stringify(await session(JSON.parse(args[0]))));
    return 0;
  }
  if (command === "compare" && args.length === 2) {
    const [before, after] = args.map((file) => JSON.parse(readFileSync(file, "utf8")));
    const result = compare(before, after);
    print(result.lines.join("\n"));
    return result.comparable ? 0 : 1;
  }
  let values;
  try {
    ({ values } = parseArgs({ args, options: { tree: { type: "string" }, label: { type: "string" }, repeat: { type: "string", default: "3" }, "check-ms": { type: "string", default: "2000" }, headroom: { type: "string", default: "real" }, checks: { type: "boolean", default: false }, only: { type: "string" }, out: { type: "string" } } }));
  } catch {
    values = null;
  }
  const repeat = Number(values?.repeat);
  const checkMs = Number(values?.["check-ms"]);
  if (command !== "run" || !values || !Number.isInteger(repeat) || repeat < 1 || !(checkMs >= 0) || !["real", "synthetic"].includes(values.headroom)) {
    print(USAGE);
    return 2;
  }
  const tree = path.resolve(values.tree ?? path.join(import.meta.dirname, ".."));
  const report = await runBenchmark({ tree, label: values.label, repeat, checkMs, headroom: values.headroom, checks: values.checks, only: values.only?.split(","), log: (line) => process.stderr.write(`${line}\n`) });
  const text = `${JSON.stringify(report, null, 1)}\n`;
  if (values.out) {
    mkdirSync(path.dirname(path.resolve(values.out)), { recursive: true });
    writeFileSync(values.out, text);
  } else print(text);
  return Object.values(report.workloads).some((workload) => workload.failed_samples) ? 1 : 0;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  process.exitCode = await main(process.argv.slice(2)).catch((error) => {
    console.error(`bench-merge: ${error.message}`);
    return 1;
  });
}
