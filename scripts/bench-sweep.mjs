#!/usr/bin/env node
import { spawn, spawnSync } from "node:child_process";
import { createHash, randomUUID } from "node:crypto";
import { closeSync, mkdirSync, openSync, readFileSync, readSync, realpathSync, statfsSync, writeFileSync } from "node:fs";
import { cpus, freemem, homedir, hostname, release, totalmem } from "node:os";
import { basename, dirname, isAbsolute, join, relative, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const EXIT = { ok: 0, regression: 1, usage: 2, incomplete: 4 };
const SECRET_NAME = /TOKEN|SECRET|PASSWORD|_KEY|_PAT(_|$)|CUSTOM_HEADERS/i;
const BUILD_ENV = /^(RUST\w*|CARGO\w*|NODE\w*|PYTHON\w*|PYTEST\w*|VITEST\w*|UV_\w+|IQLEB_\w+|GUI_SMOKE\w*|CHROME|CC|CXX|CFLAGS|CXXFLAGS|LDFLAGS|PATH|CI|TZ|LANG|LC_\w+|NO_COLOR|FORCE_COLOR)$/i;
const RUN_ENV = /^(CARGO_TARGET_DIR|IQLEB_WATCH_\w+|IQLEB_HEAVY_\w+|IQLEB_RUN_LEDGER|NODE_TEST_CONTEXT)$/i;
const SUITES = ["rust", "node", "gui", "vitest", "pytest"];
const STEPS = ["node-modules", "third-party-notices", "fmt", "docs-lint", "conflict-markers", "test-hygiene", "alloc-lint", "module-graph", "test-registry", "deny", "lock-packages", "network-crates", "clippy", "clippy-features", "api-surface", "test", "closure-copies", "ipc-contract", "msrv", "fuzzing-build", "typecheck", "frontend", "node-script-tests", "gui-smoke", "independent-readers", "mockdata", "pe-imports", "other-platform"];
const MAY_SKIP = new Set(["docs-lint", "closure-copies", "msrv", "independent-readers", "pe-imports"]);
const USAGE = `usage: node scripts/bench-sweep.mjs <command>
capture --out <new dir> --condition <label> [--events <watch .events file>] [--sample-ms <n>=10000] [--no-vitest-names] -- <sweep command>...
inspect --log <sweep log> [--vitest <report.json>] [--pytest <junit.xml>]
compare --baseline <evidence.json>@<digest>... --baseline-commit <sha>
        --candidate <evidence.json>@<digest>... --candidate-commit <sha> [--knob <ENV NAME>]... [--allow-added]
Exit 0 complete and equivalent, 1 a test was removed, added or changed outcome, 2 usage, 4 rejected or incomplete evidence.`;

class Usage extends Error {}

const digest = (data) => createHash("sha256").update(data).digest("hex");
const clean = (text) => text.replace(/\x1b\[[0-9;]*m/g, "").replace(/\r/g, "");
const seconds = (value) => Math.round(value * 10) / 10;

function add(inventory, id, outcome) {
  inventory.set(id, [...(inventory.get(id) ?? []), outcome].sort());
}

const count = (inventory, outcome) => [...inventory.values()].flat().filter((found) => !outcome || found === outcome).length;

function section(lines, start, end) {
  const from = lines.findLastIndex((line) => start.test(line));
  if (from < 0) return null;
  const length = lines.slice(from + 1).findIndex((line) => end.test(line));
  return lines.slice(from + 1, length < 0 ? lines.length : from + 1 + length);
}

function parseRust(lines, problems) {
  const inventory = new Map();
  let binary = "";
  let suite = null;
  let awaiting = false;
  const unfinished = () => {
    if (suite || awaiting) problems.push(`rust: ${binary} has no result`);
    suite = null;
    awaiting = false;
  };
  const close = (totals) => {
    const resolved = { ok: 0, failed: 0, ignored: 0 };
    let repeats = 0;
    for (const [name, outcomes] of suite.tests) {
      const outcome = ["ignored", "failed", "ok"].find((candidate) => outcomes.includes(candidate));
      repeats += outcomes.length - 1;
      resolved[outcome]++;
      if (outcomes.length > 1 && !suite.children) problems.push(`rust: ${binary} :: ${name} is reported twice`);
      if (inventory.has(`${binary} :: ${name}`)) problems.push(`rust: ${binary} :: ${name} is reported twice`);
      add(inventory, `${binary} :: ${name}`, outcome);
    }
    if (suite.tests.size !== suite.declared) problems.push(`rust: ${binary} declares ${suite.declared} tests and names ${suite.tests.size}`);
    if (suite.open.length) problems.push(`rust: ${binary} has a child process without a result`);
    if (suite.children && repeats > suite.children) problems.push(`rust: ${binary} repeats more tests than its child processes ran`);
    if (totals.join() !== [resolved.ok, resolved.failed, resolved.ignored].join()) problems.push(`rust: ${binary} reports other counts than the named tests`);
    suite = null;
  };
  for (const line of lines) {
    const running = /^\s+Running (?:unittests )?(.+?) \((.+)\)$/.exec(line);
    const docs = /^\s+Doc-tests (\S+)$/.exec(line);
    if (running || docs) {
      unfinished();
      if (docs) binary = `doc ${docs[1]}`;
      else {
        const path = running[2].replaceAll("\\", "/");
        const owner = /\/build\/([^/]+)\//.exec(path)?.[1] ?? path.split("/").at(-1).replace(/(-[0-9a-f]{16})?(\.exe)?$/, "");
        binary = `${owner} ${running[1].replaceAll("\\", "/")}`;
      }
      awaiting = true;
      continue;
    }
    const started = /^running (\d+) tests?$/.exec(line);
    if (started) {
      if (!suite && !awaiting) {
        problems.push(`rust: a test run after ${binary || "no binary"} has no binary header`);
        continue;
      }
      awaiting = false;
      if (!suite) suite = { tests: new Map(), declared: Number(started[1]), open: [], children: 0 };
      else {
        suite.open.push(Number(started[1]));
        suite.children += Number(started[1]);
      }
      continue;
    }
    if (!suite) {
      if (line.startsWith("test result: ")) problems.push(`rust: ${binary} has a result without its test count`);
      continue;
    }
    const test = /^test (.+?)(?: - should panic)? \.\.\. (ok|FAILED|ignored)(?:, .*)?$/.exec(line);
    const result = /^test result: (?:ok|FAILED)\. (\d+) passed; (\d+) failed; (\d+) ignored;/.exec(line);
    if (test) add(suite.tests, test[1].replaceAll("\\", "/"), test[2].toLowerCase());
    else if (result && suite.open.length) {
      const match = suite.open.indexOf(Number(result[1]) + Number(result[2]) + Number(result[3]));
      if (match < 0) problems.push(`rust: ${binary} has a child process with other counts than it declared`);
      suite.open.splice(Math.max(match, 0), 1);
    } else if (result) close(result.slice(1).map(Number));
  }
  unfinished();
  return inventory;
}

function parseNode(lines, problems) {
  const inventory = new Map();
  const names = [];
  const end = lines.findIndex((line) => /^ℹ tests \d+$/.test(line));
  if (end < 0) {
    problems.push("node: no totals");
    return inventory;
  }
  for (const line of lines.slice(0, end)) {
    const found = /^( *)([▶✔✖﹣]) (.*)$/.exec(line);
    if (!found) continue;
    const [, indent, mark, rest] = found;
    const level = indent.length / 2;
    const name = rest.replace(/ \([\d.]+ms\)( # .*)?$/, "");
    const directive = / \([\d.]+ms\) # (SKIP|TODO)\b/.exec(rest)?.[1];
    names.length = level;
    if (mark === "▶") {
      names[level] = name;
      continue;
    }
    add(inventory, [...names, name].join(" > "), directive === "TODO" ? "todo" : directive || mark === "﹣" ? "skipped" : mark === "✔" ? "ok" : "failed");
  }
  const total = (name) => {
    const found = lines.slice(end).filter((line) => line.startsWith(`ℹ ${name} `));
    return found.length === 1 ? Number(found[0].split(" ")[2]) : NaN;
  };
  const [tests, suites, pass, fail, cancelled, skipped, todo] = ["tests", "suites", "pass", "fail", "cancelled", "skipped", "todo"].map(total);
  const [passing, skipping] = [count(inventory, "ok") - pass, count(inventory, "skipped") - skipped];
  const agrees = tests === pass + fail + cancelled + skipped + todo && count(inventory) === tests + suites && count(inventory, "todo") === todo && count(inventory, "failed") === fail + cancelled && passing >= 0 && skipping >= 0 && passing + skipping === suites;
  if (!agrees) problems.push("node: the named results differ from the reported totals");
  return inventory;
}

function parseGui(lines, problems) {
  const inventory = new Map();
  for (const line of lines) {
    const found = /^(?: {2}(ok) {2}|(FAIL) {2})(.+)$/.exec(line);
    if (found) add(inventory, found[3], found[1] ? "ok" : "failed");
  }
  const totals = lines.map((line) => /^(\d+)\/(\d+) checks passed$/.exec(line)).filter(Boolean);
  const [total] = totals;
  if (totals.length !== 1 || Number(total[1]) !== count(inventory, "ok") || Number(total[2]) !== count(inventory)) problems.push("gui: the named checks differ from the reported total");
  return inventory;
}

function parseVitest(lines, report, root, problems) {
  const inventory = new Map();
  const output = lines.join("\n");
  const tests = /^ +Tests +(.+?) \((\d+)\)$/m.exec(output);
  const files = /^ Test Files +.+? \((\d+)\)$/m.exec(output);
  if (!tests || !files) {
    problems.push("vitest: no totals in the sweep log");
    return inventory;
  }
  if (!report) return null;
  const names = { passed: "ok", failed: "failed", skipped: "skipped", pending: "skipped", todo: "todo" };
  const base = root.replaceAll("\\", "/");
  for (const file of report.testResults ?? []) {
    const path = file.name.replaceAll("\\", "/");
    for (const test of file.assertionResults ?? []) {
      if (!path.trim() || !test.fullName?.trim()) problems.push("vitest: a test has no file or name");
      else add(inventory, `${base ? relative(base, path).replaceAll("\\", "/") : path} :: ${test.fullName}`, names[test.status] ?? test.status);
    }
  }
  const reported = (name) => Number(new RegExp(`(\\d+) ${name}`).exec(tests[1])?.[1] ?? 0);
  const outcomes = { ok: reported("passed"), failed: reported("failed"), skipped: reported("skipped"), todo: reported("todo") };
  const differs = Object.entries(outcomes).some(([outcome, expected]) => count(inventory, outcome) !== expected);
  if (new Set(report.testResults?.map((file) => file.name)).size !== report.testResults?.length) problems.push("vitest: a test file is reported twice");
  if (differs || count(inventory) !== Number(tests[2]) || report.testResults?.length !== Number(files[1])) problems.push("vitest: the named report differs from the totals in the sweep log");
  return inventory;
}

const XML = { "&lt;": "<", "&gt;": ">", "&quot;": '"', "&apos;": "'", "&amp;": "&" };

function parsePytest(lines, junit, problems) {
  const totals = lines.map((line) => /^=+ (.+) in [\d.]+s.*=+$/.exec(line)).findLast(Boolean)?.[1];
  if (!totals) {
    problems.push("pytest: no totals in the sweep log");
    return new Map();
  }
  if (!junit) return null;
  const inventory = new Map();
  const attribute = (tag, name) => (new RegExp(` ${name}="([^"]*)"`).exec(tag)?.[1] ?? "").replace(/&(lt|gt|quot|apos|amp);/g, (entity) => XML[entity]);
  for (const [, tag, body = ""] of junit.matchAll(/<testcase\b([^>]*?)(?:\/>|>([\s\S]*?)<\/testcase>)/g)) {
    const outcome = /<(failure|error)\b/.test(body) ? "failed" : /<skipped\b/.test(body) ? "skipped" : "ok";
    const [owner, name] = [attribute(tag, "classname"), attribute(tag, "name")];
    if (!name.trim() || (!owner.trim() && !body.includes('message="collection skipped"'))) problems.push("pytest: a test has no class or name");
    else add(inventory, `${owner} :: ${name}`, outcome);
  }
  const reported = (name) => Number(new RegExp(`(\\d+) ${name}`).exec(totals)?.[1] ?? 0);
  if (count(inventory, "failed") !== reported("failed") + reported("error") || count(inventory, "ok") !== reported("passed") + reported("xpassed") || count(inventory, "skipped") !== reported("skipped") + reported("xfailed")) problems.push("pytest: the named report differs from the totals in the sweep log");
  return inventory;
}

export function parseSweep(text, { vitest, pytest, root = "" } = {}) {
  const lines = clean(text).split("\n");
  const problems = [];
  const missing = [];
  const steps = new Map();
  const summaries = lines.filter((line) => line.startsWith("=== preflight summary")).length;
  if (summaries > 1) problems.push("the log holds more than one preflight summary");
  const summary = lines.findLastIndex((line) => line.startsWith("=== preflight summary"));
  let head = null;
  for (const line of summary < 0 ? [] : lines.slice(summary)) {
    const named = /^HEAD {2}([0-9a-f]{40})$/.exec(line)?.[1];
    if (named && head) problems.push("the preflight summary names HEAD twice");
    head ??= named ?? null;
    const step = /^(PASS|SKIP|FAIL) {2}(\S+)(?: \([^)]*:[^)]*\))?(?: {2}\((\d+(?:\.\d+)?)s\b.*\))?/.exec(line);
    if (!step) continue;
    if (steps.has(step[2])) problems.push(`step ${step[2]} is listed twice in the summary`);
    else steps.set(step[2], { status: step[1], seconds: step[3] ? Number(step[3]) : null });
  }
  if (!head) problems.push("no preflight summary with a HEAD line");
  for (const name of STEPS) if (!steps.has(name)) problems.push(`step ${name} is missing from the summary`);
  for (const [name, step] of steps) {
    if (!STEPS.includes(name)) problems.push(`step ${name} is not a known full sweep step`);
    if (step.status === "FAIL") problems.push(`step ${name} failed`);
    else if (step.status === "SKIP" && !MAY_SKIP.has(name)) problems.push(`step ${name} was skipped`);
    else if (step.status === "PASS" && !Number.isFinite(step.seconds)) problems.push(`step ${name} has no duration`);
  }
  const parts = {
    rust: ["test", section(lines, /^run {3}test(?: |$)/, /^(pass|FAIL) {2}test(?: |$)/), (found) => parseRust(found, problems)],
    node: ["node-script-tests", section(lines, /^run {3}node-script-tests/, /^(pass|FAIL) {2}node-script-tests/), (found) => parseNode(found, problems)],
    gui: ["gui-smoke", section(lines, /^=== gui-smoke output ===/, /^(run {3}|skip {2}|pass {2}|=== )/), (found) => parseGui(found, problems)],
    vitest: ["frontend", section(lines, /^=== node lane output ===/, /^(run {3}node-script-tests|=== preflight summary)/), (found) => parseVitest(found, vitest, root, problems)],
    pytest: ["mockdata", section(lines, /^run {3}mockdata/, /^(pass|FAIL) {2}mockdata/), (found) => parsePytest(found, pytest, problems)],
  };
  const inventories = {};
  for (const suite of SUITES) {
    const [step, found, parse] = parts[suite];
    if (steps.get(step)?.status !== "PASS") {
      missing.push(`${suite}: step ${step} did not pass`);
      continue;
    }
    const inventory = found ? parse(found) : new Map();
    if (inventory === null) missing.push(`${suite}: names and outcomes were not captured, only totals`);
    else if (!inventory.size) missing.push(`${suite}: no named test was found`);
    else {
      if (count(inventory, "failed")) problems.push(`${suite}: a test failed`);
      inventories[suite] = inventory;
    }
  }
  return { head, steps, inventories, problems, missing };
}

function git(cwd, args) {
  const result = spawnSync("git", args, { cwd, encoding: "utf8", input: "" });
  if (result.status !== 0) throw new Usage(`git cannot read the checkout at ${cwd}`);
  return result.stdout.trim();
}

function version(command, args, cwd) {
  const result = spawnSync(command, args, { cwd, encoding: "utf8", input: "" });
  return result.status === 0 ? result.stdout.trim() : null;
}

function optionalDigest(file) {
  try {
    return digest(readFileSync(file));
  } catch (error) {
    if (error.code !== "ENOENT") throw error;
    return null;
  }
}

function identity(env, cwd, root) {
  const home = env.CARGO_HOME ?? join(homedir(), ".cargo");
  const values = Object.entries(env).filter(([name]) => BUILD_ENV.test(name) && !RUN_ENV.test(name));
  return {
    host: digest([hostname(), process.platform, process.arch, release(), cpus().length, totalmem()].join("|")).slice(0, 16),
    hardware: { platform: process.platform, release: release(), cpus: cpus().length, memoryGiB: seconds(totalmem() / 2 ** 30) },
    toolchain: { node: process.version, rustc: version("rustc", ["-vV"], cwd), cargo: version("cargo", ["-V"], cwd) },
    cargoConfig: [optionalDigest(join(home, "config.toml")), optionalDigest(join(home, "config"))],
    env: Object.fromEntries(values.map(([name, value]) => [name.toUpperCase(), digest(value.split(root).join("<root>"))]).sort()),
  };
}

function sampler(cwd) {
  const times = () => cpus().reduce((sum, { times: t }) => [sum[0] + t.user + t.sys + t.nice + t.irq, sum[1] + t.idle], [0, 0]);
  const samples = [];
  let last = times();
  return {
    samples,
    take() {
      const now = times();
      const [busy, idle] = [now[0] - last[0], now[1] - last[1]];
      last = now;
      const { bavail, bsize } = statfsSync(cwd);
      samples.push({ cpu: busy + idle > 0 ? busy / (busy + idle) : null, freeMemory: freemem(), freeDisk: bavail * bsize });
    },
    summary() {
      const cpu = samples.map((sample) => sample.cpu).filter((value) => value !== null);
      const gib = (value) => seconds(value / 2 ** 30);
      return {
        samples: samples.length,
        meanCpu: cpu.length ? Math.round((100 * cpu.reduce((sum, value) => sum + value, 0)) / cpu.length) : null,
        minFreeMemoryGiB: gib(Math.min(...samples.map((sample) => sample.freeMemory))),
        minFreeDiskGiB: gib(Math.min(...samples.map((sample) => sample.freeDisk))),
      };
    },
  };
}

function run(command, args, { cwd, env, log, echo, tick, interval }) {
  return new Promise((done) => {
    const handle = openSync(log, "wx");
    const reader = openSync(log, "r");
    const buffer = Buffer.alloc(1 << 16);
    const drain = () => {
      for (let read; (read = readSync(reader, buffer)) > 0; ) echo(buffer.subarray(0, read));
    };
    const started = performance.now();
    const child = spawn(command, args, { cwd, env, stdio: ["ignore", handle, handle], windowsHide: true });
    const timers = [setInterval(drain, 500), setInterval(tick, interval)];
    let finished = false;
    const finish = (status, error) => {
      if (finished) return;
      finished = true;
      timers.forEach(clearInterval);
      tick();
      drain();
      closeSync(handle);
      closeSync(reader);
      done({ status, error, wallSec: seconds((performance.now() - started) / 1000) });
    };
    child.on("error", (error) => finish(null, error.message));
    child.on("close", (status, signal) => finish(status, signal));
  });
}

function queueWait(events) {
  if (!events) return null;
  const acquired = readFileSync(events, "utf8").split("\n").filter(Boolean).map((line) => JSON.parse(line)).filter((event) => event.event === "acquire");
  if (!acquired.length) return null;
  return seconds(acquired.reduce((sum, event) => sum + event.waitedSec, 0));
}

function options(args, { values = [], lists = [], flags = [] }) {
  const found = Object.fromEntries(lists.map((name) => [name, []]));
  for (let index = 0; index < args.length; index++) {
    const name = args[index].replace(/^--/, "");
    if (!args[index].startsWith("--")) throw new Usage(USAGE);
    if (flags.includes(name)) found[name] = true;
    else if (![...values, ...lists].includes(name) || args[index + 1] === undefined) throw new Usage(USAGE);
    else if (lists.includes(name)) found[name].push(args[++index]);
    else found[name] = args[++index];
  }
  return found;
}

async function capture(args, { cwd, env, print, echo }) {
  const split = args.indexOf("--");
  const command = split < 0 ? [] : args.slice(split + 1);
  const given = options(args.slice(0, Math.max(split, 0)), { values: ["out", "condition", "events", "sample-ms"], flags: ["no-vitest-names"] });
  const interval = Number(given["sample-ms"] ?? 10000);
  if (!command.length || !given.out || !given.condition || !(interval >= 100)) throw new Usage(USAGE);
  const root = realpathSync(git(cwd, ["rev-parse", "--show-toplevel"]));
  const state = () => ({ commit: git(cwd, ["rev-parse", "HEAD"]), clean: git(cwd, ["status", "--porcelain"]) === "" });
  const before = state();
  const requested = resolve(cwd, given.out);
  const target = join(realpathSync(dirname(requested)), basename(requested));
  const inside = relative(root, target);
  if (!inside.startsWith("..") && !isAbsolute(inside)) throw new Usage("--out must be outside the checkout");
  mkdirSync(target);
  const base = Object.fromEntries(Object.entries(env).filter(([name]) => name !== "NODE_TEST_CONTEXT" && !SECRET_NAME.test(name)));
  const junit = join(target, "pytest.xml").replaceAll("\\", "/");
  const child = { ...base, PYTEST_ADDOPTS: `${base.PYTEST_ADDOPTS ?? ""} --junit-xml="${junit}"`.trim() };
  const pinned = identity(base, cwd, root);
  const pressure = sampler(cwd);
  const startedAt = new Date().toISOString();
  const result = await run(command[0], command.slice(1), { cwd, env: child, log: join(target, "sweep.log"), echo, tick: () => pressure.take(), interval });
  let vitest = null;
  if (!given["no-vitest-names"] && result.status === 0) {
    const report = join(target, "vitest.json");
    const listed = await run(process.execPath, [join(root, "node_modules/vitest/vitest.mjs"), "run", "--reporter=json", `--outputFile=${report}`], { cwd: root, env: base, log: join(target, "vitest.log"), echo, tick: () => {}, interval });
    vitest = { exit: listed.status, wallSec: listed.wallSec };
  }
  const after = state();
  const evidence = {
    schema: 1,
    id: randomUUID(),
    commit: before.commit,
    clean: before.clean && after.clean && before.commit === after.commit,
    root,
    condition: given.condition,
    command,
    ...pinned,
    startedAt,
    exit: result.status,
    error: result.error,
    wallSec: result.wallSec,
    waitSec: queueWait(given.events),
    pressure: pressure.summary(),
    vitest,
    files: Object.fromEntries(["sweep.log", "vitest.json", "pytest.xml"].map((name) => [name, optionalDigest(join(target, name))]).filter(([, value]) => value)),
  };
  const text = `${JSON.stringify(evidence, null, 1)}\n`;
  const file = join(target, "evidence.json");
  writeFileSync(file, text, { flag: "wx" });
  print(`EVIDENCE ${file}@${digest(text)} commit ${before.commit} exit ${result.status} wall ${result.wallSec}s`);
  return result.status === 0 ? EXIT.ok : EXIT.incomplete;
}

const text = (value) => typeof value === "string" && value !== "";
const amount = (value) => Number.isFinite(value) && value >= 0;
const hash = (value) => /^[0-9a-f]{64}$/.test(value);
const record = (value) => value !== null && typeof value === "object" && !Array.isArray(value);

const FIELDS = {
  id: text,
  commit: (value) => /^[0-9a-f]{40}$/.test(value),
  clean: (value) => typeof value === "boolean",
  root: text,
  condition: text,
  command: (value) => Array.isArray(value) && value.length > 0 && value.every(text),
  host: (value) => /^[0-9a-f]{16}$/.test(value),
  toolchain: (value) => record(value) && [value.node, value.rustc, value.cargo].every(text),
  cargoConfig: (value) => Array.isArray(value) && value.length === 2 && value.every((entry) => entry === null || hash(entry)),
  env: (value) => record(value) && Object.keys(value).length > 0 && Object.values(value).every(hash),
  startedAt: (value) => text(value) && !Number.isNaN(Date.parse(value)),
  exit: Number.isInteger,
  wallSec: amount,
  waitSec: (value) => value === null || amount(value),
  pressure: (value) => record(value) && Number.isInteger(value.samples) && value.samples > 0 && amount(value.meanCpu) && value.meanCpu <= 100 && amount(value.minFreeMemoryGiB) && amount(value.minFreeDiskGiB),
  vitest: (value) => record(value) && Number.isInteger(value.exit) && amount(value.wallSec),
  files: (value) => record(value) && ["sweep.log", "vitest.json", "pytest.xml"].every((name) => hash(value[name])),
};

function load(pin, commit, problems) {
  const at = pin.lastIndexOf("@");
  const file = resolve(pin.slice(0, at));
  const report = (text) => problems.push(`${basename(dirname(file))}: ${text}`);
  try {
    const text = readFileSync(file);
    if (at < 0 || digest(text) !== pin.slice(at + 1)) throw new Error("the file does not have the pinned digest");
    const evidence = JSON.parse(text);
    if (evidence.schema !== 1) throw new Error("unknown schema");
    const invalid = Object.entries(FIELDS).filter(([name, valid]) => !valid(evidence[name])).map(([name]) => name);
    if (invalid.length) {
      report(`missing or invalid ${invalid.join(", ")}`);
      return null;
    }
    const contents = {};
    for (const [name, expected] of Object.entries(evidence.files)) {
      if (basename(name) !== name) throw new Error(`unexpected file name ${name}`);
      const data = readFileSync(join(dirname(file), name));
      if (digest(data) !== expected) throw new Error(`${name} changed after the capture`);
      contents[name] = data.toString("utf8");
    }
    if (evidence.commit !== commit) report(`recorded on ${evidence.commit}, not on the pinned ${commit}`);
    if (!evidence.clean) report("the checkout was dirty or moved during the run");
    if (evidence.exit !== 0) report(`the sweep exited ${evidence.exit ?? evidence.error}`);
    if (evidence.vitest.exit !== 0) report(`the vitest name run exited ${evidence.vitest.exit}`);
    const sweep = parseSweep(contents["sweep.log"], { vitest: JSON.parse(contents["vitest.json"]), pytest: contents["pytest.xml"], root: evidence.root });
    if (sweep.head && sweep.head !== commit) report(`the sweep log names HEAD ${sweep.head}`);
    [...sweep.problems, ...sweep.missing].forEach(report);
    return { ...evidence, ...sweep, report };
  } catch (error) {
    report(`unreadable evidence: ${error.message}`);
    return null;
  }
}

function without(values, others) {
  const rest = [...others];
  return values.filter((value) => {
    const match = rest.indexOf(value);
    if (match >= 0) rest.splice(match, 1);
    return match < 0;
  });
}

function differences(before, after) {
  const found = { removed: [], added: [], changed: [] };
  for (const suite of new Set([...Object.keys(before), ...Object.keys(after)])) {
    const [left, right] = [before[suite] ?? new Map(), after[suite] ?? new Map()];
    for (const id of new Set([...left.keys(), ...right.keys()])) {
      const [was, is] = [left.get(id) ?? [], right.get(id) ?? []];
      const [lost, gained] = [without(was, is), without(is, was)];
      if (!lost.length && !gained.length) continue;
      const kind = !lost.length ? "added" : gained.length ? "changed" : "removed";
      found[kind].push(`${suite} ${id}: ${was.join() || "absent"} -> ${is.join() || "absent"}`);
    }
  }
  return found;
}

const median = (values) => {
  const sorted = [...values].sort((left, right) => left - right);
  return seconds((sorted[(sorted.length - 1) >> 1] + sorted[sorted.length >> 1]) / 2);
};

function compare(args, { print }) {
  const given = options(args, { values: ["baseline-commit", "candidate-commit"], lists: ["baseline", "candidate", "knob"], flags: ["allow-added"] });
  if (!given.baseline.length || !given.candidate.length || !given["baseline-commit"] || !given["candidate-commit"]) throw new Usage(USAGE);
  const problems = [];
  const sides = ["baseline", "candidate"].map((side) => given[side].map((pin) => load(pin, given[`${side}-commit`], problems)));
  const runs = sides.flat().filter(Boolean);
  if (new Set(runs.map((found) => found.id)).size !== runs.length) problems.push("the same run is given twice");
  const knobs = new Set(given.knob.map((name) => name.toUpperCase()));
  const stable = (found) => JSON.stringify([found.host, found.toolchain, found.cargoConfig, found.condition, found.command, Object.entries(found.env).filter(([name]) => !knobs.has(name)), [...found.steps].filter(([name]) => name !== "docs-lint").map(([name, step]) => [name, step.status]).sort()]);
  const labels = ["host", "toolchain", "cargo configuration", "condition", "command", "environment", "step outcomes"];
  for (const found of runs.slice(1)) {
    const [first, other] = [JSON.parse(stable(runs[0])), JSON.parse(stable(found))];
    const unequal = labels.filter((_, index) => JSON.stringify(first[index]) !== JSON.stringify(other[index]));
    if (unequal.length) found.report(`incompatible with the first run: ${unequal.join(", ")}`);
  }
  for (const [index, side] of sides.entries()) {
    const [first, ...rest] = side.filter(Boolean);
    for (const found of rest) if (Object.values(differences(first.inventories, found.inventories)).some((list) => list.length)) problems.push(`${index ? "candidate" : "baseline"} runs differ from each other`);
  }
  if (problems.length) {
    for (const problem of problems) print(`REJECT ${problem}`);
    return EXIT.incomplete;
  }
  const [[baseline], [candidate]] = sides;
  const { removed, added, changed } = differences(baseline.inventories, candidate.inventories);
  for (const [name, list] of Object.entries({ removed, added, changed })) for (const line of list) print(`${name.toUpperCase()} ${line}`);
  for (const suite of SUITES) print(`INVENTORY ${suite} ${count(baseline.inventories[suite])} -> ${count(candidate.inventories[suite])}`);
  const row = (name, values) => print(`${name} ${values.map((value) => value ?? "not measured").join(" -> ")}`);
  const both = (read) => sides.map((side) => (side.every((found) => read(found) !== null && read(found) !== undefined) ? median(side.map(read)) : null));
  row("WALL_S", both((found) => found.wallSec));
  row("WAIT_S", both((found) => found.waitSec));
  for (const name of baseline.steps.keys()) row(`STEP_S ${name}`, both((found) => found.steps.get(name)?.seconds));
  for (const name of ["meanCpu", "minFreeMemoryGiB", "minFreeDiskGiB"]) row(`HOST ${name}`, both((found) => found.pressure[name]));
  print(`RUNS ${sides[0].length} -> ${sides[1].length}`);
  const failed = removed.length || changed.length || (added.length && !given["allow-added"]);
  print(failed ? "RESULT DIFFERENT" : "RESULT EQUIVALENT");
  return failed ? EXIT.regression : EXIT.ok;
}

function inspect(args, { cwd, print }) {
  const given = options(args, { values: ["log", "vitest", "pytest"] });
  if (!given.log) throw new Usage(USAGE);
  const read = (file) => readFileSync(resolve(cwd, file), "utf8");
  const sweep = parseSweep(read(given.log), { vitest: given.vitest && JSON.parse(read(given.vitest)), pytest: given.pytest && read(given.pytest) });
  print(`HEAD ${sweep.head ?? "unknown"}`);
  for (const [name, step] of sweep.steps) print(`${step.status} ${name}${step.seconds === null ? "" : ` ${step.seconds}s`}`);
  for (const [suite, inventory] of Object.entries(sweep.inventories)) print(`INVENTORY ${suite} ${count(inventory)} (${["ok", "failed", "skipped", "ignored"].map((outcome) => `${outcome} ${count(inventory, outcome)}`).join(", ")})`);
  for (const problem of sweep.problems) print(`PROBLEM ${problem}`);
  for (const gap of sweep.missing) print(`MISSING ${gap}`);
  return sweep.problems.length || sweep.missing.length ? EXIT.incomplete : EXIT.ok;
}

export async function main(argv, { cwd = process.cwd(), env = process.env, print = console.log, echo = (chunk) => process.stdout.write(chunk) } = {}) {
  const [command, ...args] = argv;
  try {
    if (command === "capture") return await capture(args, { cwd, env, print, echo });
    if (command === "compare") return compare(args, { print });
    if (command === "inspect") return inspect(args, { cwd, print });
    throw new Usage(USAGE);
  } catch (error) {
    if (!(error instanceof Usage) && !error.code) throw error;
    print(error.message);
    return EXIT.usage;
  }
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) process.exitCode = await main(process.argv.slice(2));
