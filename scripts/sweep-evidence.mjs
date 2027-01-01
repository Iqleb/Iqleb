#!/usr/bin/env node
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { closeSync, mkdirSync, openSync, readFileSync, realpathSync, statSync, writeFileSync } from "node:fs";
import { cpus, homedir, hostname, release, tmpdir } from "node:os";
import { basename, dirname, isAbsolute, join, relative, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const EXIT = { clear: 0, regression: 1, usage: 2, baseline: 3, incomplete: 4 };
const MAX_TTL_HOURS = 72;
const RUNS = 2;
const MAX_LOG_BYTES = 64 * 1024 * 1024;
const SECRET_NAME = /TOKEN|SECRET|PASSWORD|_KEY|_PAT(_|$)|CUSTOM_HEADERS/i;
const BUILD_ENV = /^(RUST\w*|CARGO\w*|NODE\w*|NEXTEST\w*|PROPTEST\w*|QUICKCHECK\w*|PYTHON\w*|IQLEB_\w+|CC|CXX|CFLAGS|CXXFLAGS|LDFLAGS|PATH|CI|TZ|LANG|LC_\w+|SOURCE_DATE_EPOCH|FORCE_COLOR|NO_COLOR)$/i;
const RUN_ENV = /^(CARGO_TARGET_DIR|IQLEB_WATCH_\w+|IQLEB_HEAVY_\w+|IQLEB_RUN_LEDGER)$/i;
const CRITICAL = /data.?lo(ss|st)|overwrit|clobber|delet|secur|privacy|secret|credential|leak|network|hostile|traversal|signing|(?<![a-z/-])release(?![a-z])|\bdeny\b/i;
const CRASH = /stack overflow|SIGSEGV|SIGABRT|SIGBUS|SIGILL|ACCESS_VIOLATION|STATUS_STACK|0xc0000005|0xc00000fd|memory allocation of|heap out of memory/i;
const CANCELLED = /failureType: '(cancelledByParent|testTimeoutFailure|testAborted)'/;
const USAGE = `usage: node scripts/sweep-evidence.mjs <command>
record --out <new dir> --owner <name> [--ttl-hours <n>=24] -- <test command>...
compare --baseline <evidence.json>@<digest> --baseline-commit <sha>
        --candidate <evidence.json>@<digest> --candidate-commit <sha> [--critical <text>]...
Exit 0 candidate passed, 1 regression, 2 usage, 3 failures match the baseline (still red), 4 incomplete evidence.`;

class Usage extends Error {}

const digest = (data) => createHash("sha256").update(data).digest("hex");

function git(cwd, args) {
  const result = spawnSync("git", args, { cwd, encoding: "utf8", input: "", maxBuffer: 1 << 28 });
  return { ok: result.status === 0, out: (result.stdout ?? "").trim() };
}

function version(command, args, cwd) {
  const result = spawnSync(command, args, { cwd, encoding: "utf8", input: "" });
  return result.status === 0 ? result.stdout.trim() : null;
}

function host() {
  const parts = [hostname(), process.platform, process.arch, release(), cpus().length];
  return { id: digest(parts.join("|")).slice(0, 16), platform: process.platform, arch: process.arch, release: release(), cpus: cpus().length };
}

function checkout(cwd) {
  const commit = git(cwd, ["rev-parse", "HEAD"]);
  const status = git(cwd, ["status", "--porcelain"]);
  if (!commit.ok || !status.ok) throw new Usage(`git cannot read the checkout at ${cwd}`);
  return { commit: commit.out, clean: status.out === "" };
}

function cargoConfig() {
  const home = process.env.CARGO_HOME ?? join(homedir(), ".cargo");
  return ["config.toml", "config"].map((name) => {
    try {
      return digest(readFileSync(join(home, name)));
    } catch (error) {
      if (error.code !== "ENOENT") throw error;
      return null;
    }
  });
}

function fingerprint(env, root) {
  const values = Object.entries(env).filter(([name]) => BUILD_ENV.test(name) && !RUN_ENV.test(name));
  return Object.fromEntries(values.map(([name, value]) => [name.toUpperCase(), digest(value.split(root).join("<root>"))]).sort());
}

function options(args, names) {
  const found = { critical: [] };
  for (let index = 0; index < args.length; index += 2) {
    const name = args[index].replace(/^--/, "");
    if (!args[index].startsWith("--") || !names.includes(name) || args[index + 1] === undefined) throw new Usage(USAGE);
    if (name === "critical") found.critical.push(args[index + 1]);
    else found[name] = args[index + 1];
  }
  return found;
}

function record(args, { cwd, print, now }) {
  const split = args.indexOf("--");
  const command = split < 0 ? [] : args.slice(split + 1);
  const { out, owner, "ttl-hours": ttl = "24" } = options(args.slice(0, Math.max(split, 0)), ["out", "owner", "ttl-hours"]);
  const hours = Number(ttl);
  if (!command.length || !out || !owner || !(hours > 0 && hours <= MAX_TTL_HOURS)) throw new Usage(USAGE);
  const top = git(cwd, ["rev-parse", "--show-toplevel"]);
  if (!top.ok) throw new Usage(`git cannot read the checkout at ${cwd}`);
  const root = realpathSync(top.out);
  const directory = relative(root, realpathSync(cwd)).replaceAll("\\", "/") || ".";
  const before = checkout(cwd);
  const requested = resolve(cwd, out);
  let target;
  try {
    target = join(realpathSync(dirname(requested)), basename(requested));
  } catch {
    throw new Usage("the parent folder of --out does not exist");
  }
  const inside = relative(root, target);
  if (!inside.startsWith("..") && !isAbsolute(inside)) throw new Usage("--out must be outside the checkout");
  mkdirSync(target);
  const file = join(target, "evidence.json");
  const env = Object.fromEntries(Object.entries(process.env).filter(([name]) => !SECRET_NAME.test(name)));
  Object.assign(env, { CARGO_TERM_COLOR: "never", NO_COLOR: "1" });
  delete env.NODE_TEST_CONTEXT;
  const recorded = [];
  for (let run = 1; run <= RUNS; run++) {
    const log = `run-${run}.log`;
    const handle = openSync(join(target, log), "wx");
    const result = spawnSync(command[0], command.slice(1), { cwd, env, stdio: ["ignore", handle, handle] });
    closeSync(handle);
    recorded.push({ status: result.status, error: result.error?.message ?? result.signal ?? null, log, sha256: digest(readFileSync(join(target, log))) });
  }
  const after = checkout(cwd);
  const evidence = {
    schema: 2,
    commit: before.commit,
    clean: before.clean && after.clean && before.commit === after.commit,
    root,
    temp: tmpdir(),
    directory,
    command,
    cargoConfig: cargoConfig(),
    toolchain: { node: process.version, rustc: version("rustc", ["-vV"], cwd), cargo: version("cargo", ["-V"], cwd) },
    env: fingerprint(env, top.out),
    host: host(),
    owner,
    recordedAt: new Date(now()).toISOString(),
    expiresAt: new Date(now() + hours * 3_600_000).toISOString(),
    runs: recorded,
  };
  const text = `${JSON.stringify(evidence, null, 1)}\n`;
  writeFileSync(file, text, { flag: "wx" });
  print(`EVIDENCE ${file}@${digest(text)} commit ${before.commit} exits ${recorded.map((run) => run.status).join(",")}`);
  return EXIT.clear;
}

function normalize(text, evidence) {
  let result = text.replace(/\x1b\[[0-9;]*m/g, "").replace(/\r/g, "").replace(/\\+/g, "/");
  for (const [path, name] of [[evidence.root, "<root>"], [evidence.temp, "<temp>"]]) {
    const plain = path.replace(/\\+/g, "/");
    result = result.split(encodeURI(plain)).join(name).split(plain).join(name);
  }
  return result
    .replace(/\.tmp[A-Za-z0-9]{6}\b/g, ".tmp<id>")
    .replace(/^(thread '[^']*') \(\d+\) panicked/gm, "$1 panicked")
    .replace(/duration_ms:? [\d.]+/g, "duration_ms")
    .replace(/^note: run with .*RUST_BACKTRACE.*\n?/gm, "");
}

const add = (map, key, value) => map.set(key, [...(map.get(key) ?? []), value].sort());

function parseCargo(lines, found) {
  let binary = "";
  let suite;
  let started = 0;
  let targets = 0;
  let finished = 0;
  const problem = (text) => found.problems.push(`${binary || "a test binary"}: ${text}`);
  for (let index = 0; index < lines.length; index++) {
    const line = lines[index];
    if (/^error(\[E\d+\])?: (?!test failed, to rerun|doctest failed, to rerun|\d+ targets? failed:)/.test(line)) problem(`unexplained line: ${line}`);
    const target = /^\s+Running (.+?) \(.*?([^/]+?)(?:-[0-9a-f]{16})?(?:\.exe)?\)$/.exec(line);
    const docs = /^\s+Doc-tests (\S+)$/.exec(line);
    if (target || docs) {
      binary = target ? `${target[2]} ${target[1]}` : `doc ${docs[1]}`;
      targets++;
      continue;
    }
    if (/^running \d+ tests?$/.test(line)) {
      suite = { passed: 0, ignored: 0, failed: [], blocks: [], listed: [] };
      started++;
      continue;
    }
    if (!suite) continue;
    const test = /^test (.+?)(?: - should panic)? \.\.\. (ok|FAILED|ignored(?:, .*)?)$/.exec(line);
    const block = /^---- (.+) stdout ----$/.exec(line);
    const result = /^test result: (ok|FAILED)\. (\d+) passed; (\d+) failed; (\d+) ignored;/.exec(line);
    if (test) {
      if (test[2].startsWith("ignored")) suite.ignored++;
      else {
        add(found.ran, `${binary} :: ${test[1]}`, "");
        if (test[2] === "ok") suite.passed++;
        else suite.failed.push(test[1]);
      }
    } else if (block) {
      let end = index + 1;
      while (end < lines.length && !/^(---- .+ stdout ----|failures:|test result: .*)$/.test(lines[end])) end++;
      const cause = lines.slice(index + 1, end).join("\n").trim();
      if (!cause) problem(`${block[1]} failed without a cause`);
      add(found.failures, `${binary} :: ${block[1]}`, cause);
      suite.blocks.push(block[1]);
      index = end - 1;
    } else if (line === "failures:") {
      while (/^    \S/.test(lines[index + 1] ?? "")) suite.listed.push(lines[++index].slice(4));
    } else if (result) {
      const ids = (names) => JSON.stringify([...names].sort());
      const counts = [suite.passed, suite.failed.length, suite.ignored];
      if (result.slice(2).map(Number).join() !== counts.join() || (result[1] === "FAILED") !== suite.failed.length > 0) problem("reported counts differ from the parsed tests");
      if (ids(suite.failed) !== ids(suite.blocks) || ids(suite.failed) !== ids(suite.listed)) problem("failed tests, causes and the failure list differ");
      finished++;
      suite = undefined;
    }
  }
  if (started !== finished || (targets && targets !== finished)) problem("a test binary did not report a result");
}

function parseTap(lines, found) {
  const names = [];
  const open = [];
  const failedBelow = [];
  const totals = { tests: 0, suites: 0, pass: 0, fail: 0, cancelled: 0, skipped: 0, todo: 0 };
  let plans = 0;
  for (let index = 0; index < lines.length; index++) {
    const subtest = /^((?:    )*)# Subtest: (.*)$/.exec(lines[index]);
    if (subtest) {
      names.length = subtest[1].length / 4;
      names[subtest[1].length / 4] = subtest[2];
      continue;
    }
    const plan = /^((?:    )*)1\.\.(\d+)$/.exec(lines[index]);
    if (plan) {
      const level = plan[1].length / 4;
      if ((open[level] ?? 0) !== Number(plan[2])) found.problems.push("a TAP plan differs from its results");
      open[level] = 0;
      if (!level) plans++;
      continue;
    }
    const test = /^((?:    )*)(not )?ok (\d+) - (.*?)( # (SKIP|TODO).*)?$/.exec(lines[index]);
    if (!test) continue;
    const [, indent, not, number, name, , directive] = test;
    const level = indent.length / 4;
    const id = [...names.slice(0, level), name].join(" > ");
    open[level] = (open[level] ?? 0) + 1;
    if (Number(number) !== open[level]) found.problems.push(`${id}: a TAP result is missing or repeated`);
    if (open.slice(level + 1).some(Boolean)) found.problems.push(`${id}: a TAP plan is missing`);
    const block = [];
    if (lines[index + 1] === `${indent}  ---`) {
      for (index += 2; index < lines.length && lines[index] !== `${indent}  ...`; index++) block.push(lines[index].slice(indent.length + 2));
    }
    const text = block.filter((line) => !line.startsWith("duration_ms")).join("\n");
    const kind = /^type: '(test|suite)'$/m.exec(text)?.[1];
    if (!kind) found.problems.push(`${id}: a TAP result without a type`);
    const failed = Boolean(not) && !directive;
    const outcome = directive ? (directive === "SKIP" ? "skipped" : "todo") : !not ? "pass" : CANCELLED.test(text) ? "cancelled" : "fail";
    if (kind === "suite") totals.suites++;
    else {
      totals.tests++;
      totals[outcome]++;
    }
    const children = failedBelow[level + 1];
    failedBelow[level + 1] = false;
    failedBelow[level] ||= failed;
    if (directive) continue;
    if (kind === "test") add(found.ran, id, "");
    if (!not) continue;
    if (text.includes("failureType: 'subtestsFailed'")) {
      if (!children) found.problems.push(`${id}: failed subtests without a failing child`);
      continue;
    }
    if (!/^error: /m.test(text) || text.includes("error: 'test failed'")) found.problems.push(`${id}: failed without a cause in its report`);
    add(found.failures, id, text);
  }
  if (plans !== 1 || open.some(Boolean)) found.problems.push("the TAP report is truncated");
  for (const [name, count] of Object.entries(totals)) {
    const reported = lines.filter((line) => line.startsWith(`# ${name} `));
    if (reported.length !== 1 || reported[0] !== `# ${name} ${count}`) found.problems.push(`the TAP total ${name} differs from the parsed results`);
  }
}

export function parseLog(text) {
  const found = { ran: new Map(), failures: new Map(), problems: [], steps: [] };
  const lines = text.split("\n");
  if (lines.includes("TAP version 13")) parseTap(lines, found);
  if (lines.some((line) => /^running \d+ tests?$/.test(line))) parseCargo(lines, found);
  if (/^error: could not compile/m.test(text)) found.problems.push("a build failed");
  const summary = text.lastIndexOf("=== preflight summary");
  if (summary >= 0) {
    for (const [, step] of text.slice(summary).matchAll(/^FAIL {2}([^\s:]+)/gm)) {
      if (step === "test") continue;
      found.steps.push(step);
      found.problems.push(`preflight step ${step} failed and has no failure parser`);
    }
  }
  if (!found.ran.size) found.problems.push("no executed test was found");
  return found;
}

function load(side, pin, commit, now, problems, words, critical) {
  const at = pin.lastIndexOf("@");
  const file = resolve(pin.slice(0, at));
  const report = (text) => problems.push(`${side}: ${text}`);
  let text;
  let evidence;
  try {
    text = readFileSync(file);
    if (at < 0 || digest(text) !== pin.slice(at + 1)) throw new Error("the file does not have the pinned digest");
    evidence = JSON.parse(text);
    if (evidence.schema !== 2 || !Array.isArray(evidence.runs)) throw new Error("unknown schema");
  } catch (error) {
    report(`unreadable evidence: ${error.message}`);
    return undefined;
  }
  if (evidence.commit !== commit) report(`recorded on ${evidence.commit}, not on the pinned ${commit}`);
  if (!evidence.clean) report("the checkout was dirty or moved during the run");
  if (evidence.host?.id !== host().id) report("recorded on another host, not trusted here");
  const recorded = Date.parse(evidence.recordedAt);
  const expires = Date.parse(evidence.expiresAt);
  if (!(recorded <= now && now < expires && expires - recorded <= MAX_TTL_HOURS * 3_600_000)) report("expired or has invalid times");
  if (evidence.runs.length !== RUNS) report(`not exactly ${RUNS} runs, reproducibility is unknown`);
  if (typeof evidence.directory !== "string") report("the working directory is not recorded");
  const escalate = (text) => critical.add(`${side} ${text}`);
  const results = evidence.runs.slice(0, RUNS).map((run, index) => {
    const name = `run-${index + 1}.log`;
    if (CRASH.test(run.error ?? "")) escalate(`${name}: ${run.error}`);
    let log;
    try {
      const path = join(dirname(file), name);
      if (statSync(path).size > MAX_LOG_BYTES) {
        report(`${name} is larger than ${MAX_LOG_BYTES} bytes`);
        return undefined;
      }
      log = readFileSync(path);
    } catch {
      report(`${name} is missing`);
      return undefined;
    }
    if (digest(log) !== run.sha256) report(`${name} was changed after the run`);
    const normal = normalize(log.toString("utf8"), evidence);
    const found = parseLog(normal);
    if (run.status !== 0 && CRASH.test(normal)) escalate(`${name}: a crash or memory exhaustion`);
    for (const step of found.steps) if (CRITICAL.test(step)) escalate(`preflight step ${step}`);
    for (const [id, blocks] of found.failures) {
      const failure = `${id}\n${blocks.join("\n")}`;
      if (CRITICAL.test(failure) || CRASH.test(failure) || words.some((word) => failure.includes(word))) escalate(id);
    }
    for (const problem of found.problems) report(`${name}: ${problem}`);
    if (run.error || run.status === null) report(`${name}: the command did not finish (${run.error})`);
    else if (run.status !== 0 && (!found.failures.size || ![1, 101].includes(run.status))) report(`${name}: exit ${run.status} is not explained by the parsed test failures`);
    else if (run.status === 0 && found.failures.size) report(`${name}: exit 0 with test failures`);
    return { status: run.status, ...found };
  });
  const state = (run) => JSON.stringify([run?.status, [...(run?.ran ?? [])].sort(), [...(run?.failures ?? [])].sort()]);
  if (results.some((run) => state(run) !== state(results[0]))) report("flaky: the runs disagree");
  return { ...evidence, ...results[0] };
}

function compare(args, { cwd, print, now }) {
  const names = ["baseline", "baseline-commit", "candidate", "candidate-commit", "critical"];
  const given = options(args, names);
  if (names.slice(0, 4).some((name) => !given[name])) throw new Usage(USAGE);
  const problems = [];
  const critical = new Set();
  const baseline = load("baseline", given.baseline, given["baseline-commit"], now(), problems, given.critical, critical);
  const candidate = load("candidate", given.candidate, given["candidate-commit"], now(), problems, given.critical, critical);
  const changed = [];
  if (baseline && candidate) {
    for (const key of ["directory", "command", "toolchain", "env", "cargoConfig", "host"]) {
      if (JSON.stringify(baseline[key]) !== JSON.stringify(candidate[key])) problems.push(`not comparable: ${key} differs`);
    }
    if (!git(cwd, ["merge-base", "--is-ancestor", baseline.commit, candidate.commit]).ok) problems.push("not comparable: the baseline is not an ancestor of the candidate");
    const diff = git(cwd, ["diff", "--name-only", "--no-renames", baseline.commit, candidate.commit]);
    if (!diff.ok) problems.push("the changed paths cannot be read");
    else changed.push(...diff.out.split("\n").filter(Boolean));
    for (const [id, runs] of baseline.ran ?? []) {
      if ((candidate.ran?.get(id)?.length ?? 0) < runs.length) problems.push(`missing verification: the candidate did not run ${id}`);
    }
  }
  const lines = [];
  const overlaps = [];
  let regressed = false;
  let failing = 0;
  for (const [id, blocks] of candidate?.failures ?? []) {
    failing++;
    const before = baseline?.failures?.get(id);
    const kind = !before ? "new" : JSON.stringify(before) === JSON.stringify(blocks) ? "baseline" : "changed cause";
    regressed ||= kind !== "baseline";
    lines.push(`FAILURE ${kind}: ${id}`);
    const text = `${id}\n${blocks.join("\n")}`;
    const overlap = changed.filter((path) => text.includes(path));
    if (kind === "baseline" && overlap.length) overlaps.push(`overlap: ${id} names files the candidate changed (${overlap.join(", ")})`);
  }
  const verdict = problems.length ? "incomplete" : regressed ? "regression" : overlaps.length ? "incomplete" : failing ? "baseline" : "clear";
  print(`VERDICT ${verdict}`);
  for (const line of [...lines, ...[...new Set([...problems, ...overlaps])].map((problem) => `PROBLEM ${problem}`)]) print(line);
  for (const found of critical) print(`CRITICAL ${found}`);
  if (critical.size) print("ESCALATE NOW: tell the repository owner about every CRITICAL line, whatever the verdict");
  for (const [side, evidence] of [["baseline", baseline], ["candidate", candidate]]) {
    if (!evidence) continue;
    print(`PROVENANCE ${side} ${evidence.commit} on ${evidence.host.platform}-${evidence.host.arch} ${evidence.host.id}, node ${evidence.toolchain.node}, ${evidence.toolchain.cargo ?? "no cargo"}, expires ${evidence.expiresAt}`);
    print(`COMMAND ${side} ${JSON.stringify(evidence.command)}`);
  }
  if (verdict !== "clear" || critical.size) {
    print(`OWNER ${candidate?.owner ?? "unassigned"}: repair and merge, or merge-batch.mjs revert <pr>`);
    print("ESCALATE to the repository owner on the issue when the owner cannot repair or revert before the evidence expires");
    print("BLOCKED no release with this failure: this comparison attributes failures and waives nothing");
  }
  return EXIT[verdict];
}

export function main([name, ...args], { cwd = process.cwd(), print = console.log, now = Date.now } = {}) {
  try {
    const command = { record, compare }[name];
    if (!command) throw new Usage(USAGE);
    return command(args, { cwd, print, now });
  } catch (error) {
    if (!(error instanceof Usage) && error.code !== "EEXIST") throw error;
    print(error.message);
    return EXIT.usage;
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  process.exitCode = main(process.argv.slice(2));
}
