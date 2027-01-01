import { spawn, spawnSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { parseArgs, stripVTControlCharacters } from "node:util";
import { fileURLToPath } from "node:url";
import { parseBlock } from "./ci/pr-body-sweep.mjs";
import { createTestCodeIndex } from "./mutation-sweep-test-code.mjs";

const INCREMENTAL_FROM = 3;
const COMPILER_QUIET_MS = 15 * 60_000;
const USAGE = `usage: node scripts/mutation-sweep.mjs (--list <mutations.json> | --changed-since <git-ref> --cmd <command> | --verify-body <file|->) [options]

Applies one mutation at a time from a JSON list of
{ "id", "file", "from", "to", "command" }, runs the command with "sh -c" from
the root with stdin closed under scripts/watch-command.mjs, restores the exact
original bytes of the file, and prints a Markdown table followed by a fenced
mutation-sweep-v1 block (JSON with the full strings, command, line and verdict).
A verdict is killed, survived, timeout, invalid or compile-error: a mutant whose
build fails proves nothing about the tests. Only the last 64 KiB of a run's output
is read; a run that printed more is marked "output truncated" in the failing-tests
column. A mutant whose run throws gets the verdict "error: <message>", the file is
restored and the sweep goes on; a run whose watch-command ends without its .done
file throws with watch-command's exit code or signal and the end of its
stderr. Each distinct command
runs unmutated first; a red baseline aborts the sweep and prints the names of the
failing tests, or the last 20 lines of its output when it finds none. Each mutant
run of a command is killed after 3 x its baseline run time plus --margin, at most
--timeout.

  --list <file>       mutation list
  --changed-since <ref>  instead of a list, mutate the lines added or changed in
                      git diff -U0 <ref>...HEAD of non-test Rust source files (not a file
                      that only a #[cfg(test)] mod declares, nor lines of a #[cfg(test)] or #[test] item);
                      besides operator swaps it deletes statements, match arms and arm guards,
                      drops "|" alternatives, and changes saturating_*, div_ceil, .max(n) and .min(n)
  --verify-body <file|->  read a PR body (or "-" for stdin), re-run the entries of its
                      mutation-sweep-v1 block, and print "<id>: MATCH" or
                      "<id>: DIFFERENT (claimed killed, got survived)" per entry; exit 1 on
                      any DIFFERENT, 2 when the block is missing or not a JSON array of
                      entries with id, file, from, to, command and verdict.
                      Replays every entry not claimed killed plus a seeded sample of the
                      claimed killed ones (--sample, --seed); prints the seed and the ids
  --sample <n|all>    with --verify-body: how many claimed killed entries to replay (default 5)
  --seed <n>          with --verify-body: seed of the sample (default random, printed)
  --cmd <command>     the command every --changed-since mutation runs
  --timeout <sec>     per-run limit; the process tree is killed after it (default 900)
  --margin <sec>      seconds added to 3 x the baseline time for a mutant's limit (default 300)
  --only <id,...>     run only these mutation ids
  --out <file>        also write the table to this file
  --root <dir>        directory the files and commands are relative to (default: repository root)
  --max-mutants <n>   keep at most n generated mutations (default 150)
  --max-per-100 <n>   also keep at most n per 100 changed lines (default none)
  --dry-run           print the generated mutations with the verdict "not run"; run nothing
  --fail-on-survivor  exit 1 when any mutation survived or did not compile

A list of ${INCREMENTAL_FROM} or more mutants with a cargo command builds with CARGO_INCREMENTAL=1, whatever the environment
says; a command that sets the variable itself keeps its value. The incremental
caches that the sweep adds to the target directory are deleted when it ends, or
when a later sweep starts if it was killed or a compiler wrote to them just before.

Exit codes: 0 done, 1 an error row, or survivors or compile-error rows with --fail-on-survivor, 2 invalid list or red baseline.
Originals are kept in <os tmp>/iqleb-mutation-sweep/<sweep>/<id>.orig until
restored; a leftover from a sweep whose process has died is restored at the next
start, and a sweep that is still running is never touched.`;

const WATCH = fileURLToPath(new URL("./watch-command.mjs", import.meta.url));
const SWEEP_DIR = path.join(os.tmpdir(), "iqleb-mutation-sweep");
const CACHE_RECORDS = path.join(SWEEP_DIR, "caches");
const LOG_CAP = 64 * 1024;
const GIT_OUTPUT_CAP = 256 * 1024 * 1024;
const FIELDS = ["id", "file", "from", "to", "command"];
const OPERATORS = [
  [/ == /g, " != "],
  [/ != /g, " == "],
  [/ && /g, " || "],
  [/ \|\| /g, " && "],
  [/ <= /g, " < "],
  [/ >= /g, " > "],
  [/ < /g, " <= "],
  [/ > /g, " >= "],
  [/ \+ /g, " - "],
  [/ - /g, " + "],
  [/\btrue\b/g, "false"],
  [/\bfalse\b/g, "true"],
];
const once = (code, pattern) => {
  const found = [...code.matchAll(pattern)];
  return found.length === 1 ? found : [];
};
const CONSTANT = /(?<![\w.])([1-9]\d{0,8})(?:[ui](?:8|16|32|64|128|size))?(?![\w.])/g;
const ASSIGNMENT = /(?<![=!<>])=(?![=>])/;
const count = (text, char) => text.split(char).length - 1;
const ARM = /^(\s*)(?!(?:let|if|while|for|match|fn|return)\b)(\S.*?) =>(?: |$)/;
const armOf = (code) => {
  const found = ARM.exec(code);
  return found ? { from: found[1].length, pattern: found[2], to: found[1].length + (found[2].indexOf(" if ") < 0 ? found[2].length : found[2].indexOf(" if ")) } : null;
};
function alternatives(code, from, to) {
  const spans = [];
  let depth = 0;
  let start = from;
  for (let i = from; i < to; i++) {
    if ("([{".includes(code[i])) depth++;
    else if (")]}".includes(code[i])) depth--;
    else if (code[i] === "|" && depth === 0 && code[i - 1] === " " && code[i + 1] === " ") {
      spans.push([start, i - 1]);
      start = i + 2;
    }
  }
  spans.push([start, to]);
  return spans.length > 1 && code[from] !== "|" ? spans : [];
}
function matchesPattern(code, open) {
  let depth = 0;
  let comma = -1;
  for (let i = open; i < code.length; i++) {
    if ("([{".includes(code[i])) depth++;
    else if (")]}".includes(code[i]) && depth-- === 0) {
      const from = comma + 2;
      const guard = code.indexOf(" if ", from);
      return comma < 0 ? [] : alternatives(code, from, guard > 0 && guard < i ? guard : i);
    } else if (code[i] === "," && depth === 0 && comma < 0) comma = i;
  }
  return [];
}
function dropEach(spans) {
  const last = spans.length - 1;
  return [...new Set([0, Math.floor(last / 2), last])].filter((i) => i <= last && last > 0).map((i) => (i < last ? [spans[i][0], spans[i + 1][0] - spans[i][0], ""] : [spans[i - 1][1], spans[i][1] - spans[i - 1][1], ""]));
}
const EXTRA_OPERATORS = [
  (code) => once(code, /(?<![\w!=])!(?=[\w(&*])/g).map((found) => [found.index, 1, ""]),
  (code) => [...once(code, /\.min\(/g).map((found) => [found.index, 5, ".max("]), ...once(code, /\.max\(/g).map((found) => [found.index, 5, ".min("])],
  (code) => {
    if (!/[<>]|\.\.|min|max|take|skip|len\(\)/.test(code.replace(/->|=>/g, ""))) return [];
    return once(code, CONSTANT).flatMap((found) => {
      const n = Number(found[1]);
      return [n + 1, ...(n > 1 ? [n - 1] : [])].map((value) => [found.index, found[1].length, String(value)]);
    });
  },
  (code) => {
    const found = /^(\s*(?:\}\s*else\s+)?if\s+)([^{}]+?)(\s*\{\s*)$/.exec(code);
    return found && !/\blet\b/.test(found[2]) && found[2] !== "false" ? [[found[1].length, found[2].length, "false"]] : [];
  },
  (code) => {
    const text = code.trim();
    const call = /^(?!(?:return|break|continue|let|else|if|match|while|for)\b)[A-Za-z_][\w:.]*\(.*\)\??;$/.test(text);
    return call && !ASSIGNMENT.test(text) && count(text, "(") === count(text, ")") && count(text, "{") === count(text, "}") ? [[code.indexOf(text), text.length, ""]] : [];
  },
  (code) => once(code, /\bbreak;/g).map((found) => [found.index, 6, "continue;"]),
  (code) => once(code, /\bsaturating_(add|sub|mul)\b/g).flatMap((found) => [[found.index, found[0].length, `wrapping_${found[1]}`], ...(found[1] === "mul" ? [[found.index, found[0].length, "saturating_add"]] : [])]),
  (code, next) => {
    const text = code.trim();
    const arm = armOf(code);
    const unbalanced = count(text, "(") !== count(text, ")") || count(text, "{") !== count(text, "}") || count(text, "[") !== count(text, "]");
    return arm && text.endsWith(",") && !unbalanced && !/^[_|]/.test(text) && !next().startsWith("}") ? [[code.indexOf(text), text.length, ""]] : [];
  },
  (code) => {
    const arm = armOf(code);
    const spans = arm ? alternatives(code, arm.from, arm.to) : [];
    const matched = once(code, /\bmatches!\(/g)[0];
    return [...(arm?.pattern.startsWith("_") ? [] : dropEach(spans)), ...(matched ? dropEach(matchesPattern(code, matched.index + matched[0].length)) : [])];
  },
  (code) =>
    once(code, /(?<![\w.)\]])((?:[A-Za-z_][\w:.]*(?:\(\))?|\d\w*))\.div_ceil\(([\w.]+(?:\([^()]*\)[\w.]*)*(?: as \w+)?)\)/g).map((found) => {
      const bare = /(?:^|[=(,{])\s*$/.test(code.slice(0, found.index)) && !/^\s*(?:[*/%.?]|as\b)/.test(code.slice(found.index + found[0].length));
      return [found.index, found[0].length, bare ? `${found[1]} / ${found[2]}` : `(${found[1]} / ${found[2]})`];
    }),
  (code) => [...code.matchAll(/\.(?:max|min)\(\d[\d_]*(?:[ui](?:8|16|32|64|128|size))?\)/g)].slice(0, 3).map((found) => [found.index, found[0].length, ""]),
  (code) => {
    const arm = armOf(code);
    const guard = arm ? arm.pattern.indexOf(" if ") : -1;
    return guard >= 0 && !/\blet\b/.test(arm.pattern) && !/ if false$/.test(arm.pattern) ? [[arm.from + guard + 4, arm.pattern.length - guard - 4, "false"]] : [];
  },
];
const MASKED = /r(#*)".*?"\1|"(?:\\.|[^"\\])*"|'(?:\\.|[^\\'])'|\/\/.*$/g;
const SKIPPED_LINE = /^\s*(?:use\s|(?:pub(?:\([^)]*\))?\s+)?const\s+\w+:\s*&(?:'static\s+)?str\b)|\b(?:format|write|writeln|print|println|eprint|eprintln|panic|assert\w*|debug_assert\w*|unreachable|todo|unimplemented)!/;
const mask = (row) => row.replace(MASKED, (text) => (text.startsWith("//") ? "" : "_".repeat(text.length)));

function site(row, at, length, to) {
  for (let pad = 0; pad <= row.length; pad++) {
    const start = Math.max(0, at - pad);
    const end = Math.min(row.length, at + length + pad);
    const from = row.slice(start, end);
    if (row.split(from).length === 2) return { from, to: row.slice(start, at) + to + row.slice(at + length, end) };
  }
  return null;
}

function following(source, line) {
  for (let i = line; i < source.length; i++) {
    const code = mask(source[i]).trim();
    if (code) return code;
  }
  return "";
}

function fail(message) {
  process.stderr.write(`${message}\n${USAGE}\n`);
  process.exit(2);
}

function parse(argv) {
  if (argv.includes("--help")) {
    process.stdout.write(`${USAGE}\n`);
    process.exit(0);
  }
  let values;
  try {
    ({ values } = parseArgs({
      args: argv,
      options: {
        list: { type: "string" },
        "changed-since": { type: "string" },
        "verify-body": { type: "string" },
        cmd: { type: "string" },
        timeout: { type: "string" },
        margin: { type: "string" },
        only: { type: "string" },
        sample: { type: "string" },
        seed: { type: "string" },
        out: { type: "string" },
        root: { type: "string" },
        "max-mutants": { type: "string" },
        "max-per-100": { type: "string" },
        "dry-run": { type: "boolean" },
        "fail-on-survivor": { type: "boolean" },
      },
    }));
  } catch (error) {
    fail(error.message);
  }
  if (values["verify-body"] !== undefined) {
    if (values.list || values["changed-since"] !== undefined || values.cmd || values["dry-run"]) fail("--verify-body cannot be combined with --list, --changed-since, --cmd or --dry-run");
  } else if (values["changed-since"] === undefined ? !values.list : values.list || !values.cmd) fail("use either --list, or --changed-since together with --cmd");
  if ((values.sample !== undefined || values.seed !== undefined) && values["verify-body"] === undefined) fail("--sample and --seed need --verify-body");
  const sample = values.sample === undefined ? 5 : values.sample === "all" ? Infinity : Number(values.sample);
  if (!(sample === Infinity || (Number.isInteger(sample) && sample >= 0))) fail('--sample must be "all" or a non-negative integer');
  const seed = values.seed === undefined ? crypto.randomInt(2 ** 32) : Number(values.seed);
  if (!Number.isInteger(seed) || seed < 0 || seed >= 2 ** 32) fail("--seed must be an integer from 0 to 4294967295");
  const timeout = values.timeout === undefined ? 900 : Number(values.timeout);
  if (!Number.isFinite(timeout) || timeout <= 0) fail("--timeout must be a positive number");
  const margin = values.margin === undefined ? 300 : Number(values.margin);
  if (!Number.isFinite(margin) || margin <= 0) fail("--margin must be a positive number");
  const maxMutants = values["max-mutants"] === undefined ? 150 : Number(values["max-mutants"]);
  if (!Number.isInteger(maxMutants) || maxMutants <= 0) fail("--max-mutants must be a positive integer");
  const maxPer100 = values["max-per-100"] === undefined ? Infinity : Number(values["max-per-100"]);
  if (!(maxPer100 > 0)) fail("--max-per-100 must be a positive number");
  return { ...values, sample, seed, timeout, margin, maxMutants, maxPer100, root: path.resolve(values.root ?? fileURLToPath(new URL("..", import.meta.url))) };
}

function readList(file) {
  let list;
  try {
    list = JSON.parse(fs.readFileSync(file, "utf8"));
  } catch (error) {
    fail(`cannot read ${file}: ${error.message}`);
  }
  if (!Array.isArray(list) || list.length === 0) fail("the list must be a non-empty JSON array");
  return list;
}

function git(root, args) {
  const result = spawnSync("git", ["--literal-pathspecs", "-C", root, ...args], { encoding: "utf8", maxBuffer: GIT_OUTPUT_CAP, stdio: ["ignore", "pipe", "pipe"] });
  if (result.error) fail(`git ${args.at(-1)} failed: ${result.error.message}`);
  return result;
}

function isMutableSource(file) {
  const parts = file.split("/");
  const name = parts.at(-1);
  return name.endsWith(".rs") && !parts.includes("tests") && !name.endsWith("_tests.rs") && name !== "tests.rs" && !/\.generated\./.test(name);
}

function changedMutations(options) {
  const range = `${options["changed-since"]}...HEAD`;
  if (git(options.root, ["rev-parse", "--verify", "--quiet", `${options["changed-since"]}^{commit}`]).status !== 0) {
    fail(`--changed-since ${options["changed-since"]} does not resolve to a commit`);
  }
  const names = git(options.root, ["diff", "--name-status", "-z", "-M", "--relative", range]);
  if (names.status !== 0) fail(`git diff ${range} failed: ${names.stderr.trim()}`);
  const fields = names.stdout.split("\0");
  const base = [];
  const extra = [];
  let considered = 0;
  const testCode = createTestCodeIndex(options.root);
  for (let i = 0; i < fields.length - 1; ) {
    const status = fields[i++];
    const paths = fields.slice(i, i + (/^[RC]/.test(status) ? 2 : 1));
    i += paths.length;
    const file = paths.at(-1);
    if (status === "D" || !isMutableSource(file)) continue;
    const testLines = testCode(file);
    if (testLines === true) continue;
    const patch = git(options.root, ["diff", "-U0", "--no-color", "-M", "--relative", range, "--", ...paths]).stdout;
    const source = fs.readFileSync(path.resolve(options.root, file), "utf8").split("\n");
    for (const [, start, count = "1"] of patch.matchAll(/^@@ -\S+ \+(\d+)(?:,(\d+))? @@/gm)) {
      for (let line = Number(start); line < Number(start) + Number(count); line++) {
        if (testLines.has(line)) continue;
        const row = source[line - 1];
        const code = mask(row);
        if (/^\s*(\/\*|\*|#)/.test(code) || code.trim() === "") continue;
        considered++;
        if (SKIPPED_LINE.test(code)) continue;
        for (const [pattern, to] of OPERATORS) {
          const found = code.match(pattern);
          if (found?.length === 1) base.push({ file, line, from: found[0], to });
        }
        EXTRA_OPERATORS.forEach((operator, tier) => {
          for (const [at, length, to] of operator(code, () => following(source, line))) {
            const changed = site(row, at, length, to);
            if (changed) extra.push({ tier, file, line, ...changed });
          }
        });
      }
    }
  }
  extra.sort((a, b) => a.tier - b.tier);
  const all = [...base, ...extra];
  const limit = Math.min(options.maxMutants, Math.ceil((considered * options.maxPer100) / 100));
  if (all.length > limit) process.stderr.write(`mutation-sweep: capped at ${limit} of ${all.length} mutations\n`);
  return all.slice(0, limit).map(({ file, line, from, to }, index) => ({ id: `m${index + 1}`, file, line, from, to, command: options.cmd }));
}

function loadList(list, only) {
  const ids = new Set();
  for (const entry of list) {
    for (const field of FIELDS) {
      if (typeof entry?.[field] !== "string" || (entry[field] === "" && field !== "to")) fail(`each entry needs a non-empty string "${field}"`);
    }
    if (entry.line !== undefined && !Number.isInteger(entry.line)) fail('"line" must be an integer');
    if (!/^[\w.-]+$/.test(entry.id)) fail(`id "${entry.id}" may only use letters, digits, _ . -`);
    if (ids.has(entry.id)) fail(`duplicate id "${entry.id}"`);
    ids.add(entry.id);
  }
  if (!only) return list;
  const wanted = only.split(",");
  for (const id of wanted) if (!ids.has(id)) fail(`--only names unknown id "${id}"`);
  return list.filter((entry) => wanted.includes(entry.id));
}

function startTime(pid) {
  if (process.platform === "win32") return "";
  try {
    const stat = fs.readFileSync(`/proc/${pid}/stat`, "utf8");
    return stat.slice(stat.lastIndexOf(")") + 2).split(" ")[19];
  } catch {
    const ps = spawnSync("ps", ["-o", "lstart=", "-p", String(pid)], { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] });
    return (ps.stdout ?? "").trim().replace(/\W+/g, "_");
  }
}

function ownerAlive(pid, start) {
  try {
    process.kill(pid, 0);
  } catch (error) {
    if (error.code !== "EPERM") return false;
  }
  return startTime(pid) === start;
}

function entriesOf(dir) {
  try {
    return fs.readdirSync(dir, { withFileTypes: true });
  } catch {
    return [];
  }
}

const subdirectories = (dir) => entriesOf(dir).filter((entry) => entry.isDirectory()).map((entry) => path.join(dir, entry.name));

function incrementalCaches(target) {
  const profiles = subdirectories(target);
  return [...profiles, ...profiles.flatMap(subdirectories)].flatMap((dir) => subdirectories(path.join(dir, "incremental")));
}

function compilerMayWrite(cache) {
  return subdirectories(cache).some((dir) => dir.endsWith("-working") && Date.now() - (fs.statSync(dir, { throwIfNoEntry: false })?.mtimeMs ?? Date.now()) < COMPILER_QUIET_MS);
}

function deleteAddedCaches(record) {
  let added = [];
  try {
    const { target, kept } = JSON.parse(fs.readFileSync(record, "utf8"));
    added = incrementalCaches(target).filter((cache) => !kept.includes(cache));
  } catch (error) {
    process.stderr.write(`mutation-sweep: incremental caches not deleted (${error.code ?? error.message})\n`);
  }
  try {
    let busy = false;
    for (const cache of added) {
      if (compilerMayWrite(cache)) busy = true;
      else fs.rmSync(cache, { recursive: true, force: true });
    }
    if (!busy) fs.rmSync(record, { force: true });
  } catch (error) {
    process.stderr.write(`mutation-sweep: incremental caches left for a later sweep (${error.code ?? error.message})\n`);
  }
}

function deleteStaleCaches() {
  for (const { name } of entriesOf(CACHE_RECORDS)) {
    const owner = /^[0-9a-f]+-(\d+)-(.*)\.json$/.exec(name);
    if (owner && !ownerAlive(Number(owner[1]), owner[2])) deleteAddedCaches(path.join(CACHE_RECORDS, name));
  }
}

function buildIncrementally(options) {
  const target = path.resolve(options.root, process.env.CARGO_TARGET_DIR || process.env.CARGO_BUILD_TARGET_DIR || "target");
  const record = path.join(CACHE_RECORDS, `${path.basename(options.state)}.json`);
  fs.mkdirSync(CACHE_RECORDS, { recursive: true });
  fs.writeFileSync(record, JSON.stringify({ target, kept: incrementalCaches(target) }));
  process.on("exit", () => deleteAddedCaches(record));
  options.env = { CARGO_INCREMENTAL: "1" };
}

function restoreStale() {
  for (const dir of fs.readdirSync(SWEEP_DIR)) {
    const owner = /^[0-9a-f]+-(\d+)-(.*)$/.exec(dir);
    if (!owner || ownerAlive(Number(owner[1]), owner[2])) continue;
    const stale = path.join(SWEEP_DIR, dir);
    for (const name of fs.readdirSync(stale)) {
      if (!name.endsWith(".orig")) continue;
      const stem = path.join(stale, name.slice(0, -5));
      try {
        const target = fs.readFileSync(`${stem}.path`, "utf8");
        fs.writeFileSync(target, fs.readFileSync(`${stem}.orig`));
        process.stderr.write(`mutation-sweep: restored ${target} from a stale ${name}\n`);
      } catch (error) {
        process.stderr.write(`mutation-sweep: dropped unrestorable ${name} (${error.code ?? error.message})\n`);
      }
    }
    fs.rmSync(stale, { recursive: true, force: true });
  }
}

function run(label, command, options, active, limit = options.timeout) {
  const started = performance.now();
  const stem = path.join(options.state, "runs", label);
  const child = spawn(
    process.execPath,
    [WATCH, "--dir", path.dirname(stem), "--name", path.basename(stem), "--idle", "100000000", "--hard-cap", String(limit), "--grace", "0.001", "--sample", "0.5", "--", "sh", "-c", command],
    { cwd: options.root, env: { ...process.env, ...options.env }, stdio: ["ignore", "ignore", "pipe"] },
  );
  active.child = child;
  let stderr = "";
  child.stderr.setEncoding("utf8");
  child.stderr.on("data", (chunk) => (stderr = (stderr + chunk).slice(-2000)));
  return new Promise((resolve, reject) => {
    child.once("error", (error) => (stderr = error.message));
    child.once("close", (code, signal) => {
      active.child = null;
      const said = stderr.split("\n").filter((line) => !line.startsWith("watch: pid=")).join(" ").replace(/\s+/g, " ").trim();
      if (!fs.existsSync(`${stem}.done`)) return reject(new Error(`watch-command exited ${signal ?? code} without ${label}.done: ${said || "no stderr"}`));
      try {
        const done = fs.readFileSync(`${stem}.done`, "utf8");
        resolve({ exit: Number(/^EXIT=(\d+)/m.exec(done)[1]), timedOut: /^STATUS=killed/m.test(done), seconds: (performance.now() - started) / 1000, ...readTail(`${stem}.log`) });
      } catch (error) {
        reject(error);
      }
    });
  });
}

function readTail(file) {
  const fd = fs.openSync(file, "r");
  try {
    const size = fs.fstatSync(fd).size;
    const buffer = Buffer.alloc(Math.min(size, LOG_CAP));
    fs.readSync(fd, buffer, 0, buffer.length, size - buffer.length);
    return { log: buffer.toString("utf8"), truncated: size > LOG_CAP };
  } finally {
    fs.closeSync(fd);
  }
}

function failingTests(log) {
  const results = [...log.matchAll(/^test result: FAILED\. \d+ passed; (\d+) failed/gm)];
  if (results.length > 0) return String(results.reduce((sum, match) => sum + Number(match[1]), 0));
  const lines = log.match(/\.\.\. FAILED$/gm);
  return lines ? String(lines.length) : "-";
}

function failureLines(log) {
  const text = stripVTControlCharacters(log);
  const named = text.match(/^[ \t]*(?:test \S+ \.\.\. FAILED|---- \S+ stdout ----|not ok \d+ - .+|✖ .+ \(\d[\d.]*m?s\)|FAIL {2}\S+ > .+)[ \t\r]*$/gm)?.map((line) => line.trim().replace(/^FAIL {2}/, "not ok 1 - "));
  return [...new Set(named ?? text.trimEnd().split("\n").slice(-20))].map((line) => `${line}\n`).join("");
}

function verdictOf(result) {
  if (result.timedOut) return "timeout";
  if (result.exit === 0) return "survived";
  const failed = failingTests(result.log) !== "-";
  const broken = /^error(?:\[E\d+\]|: could not compile)/m.test(result.log) || (!failed && /^\s*Compiling /m.test(result.log) && !/^\s*Running /m.test(result.log));
  return broken ? "compile-error" : "killed";
}

const cell = (text) => text.replace(/\|/g, "\\|").replace(/\r?\n/g, "↵");
const clip = (text) => (text.length > 50 ? `${text.slice(0, 50)}…` : text);

function locate(text, { from, line }) {
  const rows = text.split("\n");
  const start = line ? rows.slice(0, line - 1).reduce((offset, row) => offset + row.length + 1, 0) : 0;
  const end = line ? start + (rows[line - 1]?.length ?? 0) : text.length;
  const segment = text.slice(start, end);
  return segment.split(from).length === 2 ? start + segment.indexOf(from) : -1;
}

function table(rows) {
  const lines = ["| id | file | change | verdict | failing tests |", "| --- | --- | --- | --- | --- |"];
  for (const row of rows) {
    const change = `\`${cell(clip(row.from))}\` → \`${cell(clip(row.to))}\``;
    lines.push(`| ${row.id} | ${cell(row.line ? `${row.file}:${row.line}` : row.file)} | ${change} | ${row.verdict} | ${row.failing} |`);
  }
  return `${lines.join("\n")}\n`;
}

function block(rows) {
  const entries = rows.map(({ id, file, line, from, to, command, verdict }) => ({ id, file, ...(line === undefined ? {} : { line }), from, to, command, verdict }));
  return `\`\`\`mutation-sweep-v1\n${JSON.stringify(entries)}\n\`\`\`\n`;
}

async function mutate(entry, row, options, active, limit) {
  const target = path.resolve(options.root, entry.file);
  let original;
  try {
    original = fs.readFileSync(target);
  } catch {
    return;
  }
  const text = original.toString("utf8");
  const at = locate(text, entry);
  if (at < 0) return;
  const stem = path.join(options.state, entry.id);
  fs.writeFileSync(`${stem}.orig`, original);
  fs.writeFileSync(`${stem}.path`, target);
  active.restore = () => {
    fs.writeFileSync(target, original);
    fs.rmSync(`${stem}.orig`, { force: true });
    fs.rmSync(`${stem}.path`, { force: true });
  };
  try {
    fs.writeFileSync(target, text.slice(0, at) + entry.to + text.slice(at + entry.from.length));
    const result = await run(entry.id, entry.command, options, active, limit);
    row.verdict = verdictOf(result);
    if (row.verdict === "killed") row.failing = failingTests(result.log);
    if (result.truncated) row.failing = row.failing === "-" ? "output truncated" : `${row.failing}, output truncated`;
  } finally {
    active.restore();
    active.restore = null;
  }
}

function holdSweepMarker(root) {
  const result = spawnSync("git", ["-C", root, "rev-parse", "--git-path", "iqleb-mutation-sweep"], { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] });
  if (result.status !== 0) return;
  const marker = path.join(path.resolve(root, result.stdout.trim()), String(process.pid));
  fs.mkdirSync(path.dirname(marker), { recursive: true });
  fs.writeFileSync(marker, "");
  process.on("exit", () => fs.rmSync(marker, { force: true }));
}

async function sweep(options, list) {
  holdSweepMarker(options.root);
  if (list.filter((entry) => /\bcargo\b/.test(entry.command)).length >= INCREMENTAL_FROM) buildIncrementally(options);
  const active = { child: null, restore: null };
  const interrupt = async (signal) => {
    active.restore?.();
    if (active.child) {
      const closed = new Promise((resolve) => active.child.once("close", resolve));
      active.child.kill(signal);
      await closed;
    }
    fs.rmSync(options.state, { recursive: true, force: true });
    process.exit(signal === "SIGINT" ? 130 : 143);
  };
  for (const signal of ["SIGINT", "SIGTERM"]) process.on(signal, () => interrupt(signal));

  const limits = new Map();
  for (const command of new Set(list.map((entry) => entry.command))) {
    const result = await run("baseline", command, options, active).catch((error) => ({ exit: error.message, timedOut: false, log: "" }));
    if (result.exit !== 0) {
      process.stderr.write(`mutation-sweep: baseline failed (exit ${result.exit}${result.timedOut ? ", timeout" : ""}): ${command}\n${failureLines(result.log)}`);
      fs.rmSync(options.state, { recursive: true, force: true });
      process.exit(2);
    }
    limits.set(command, Math.min(options.timeout, 3 * result.seconds + options.margin));
  }

  const rows = [];
  for (const entry of list) {
    const row = { ...entry, verdict: "invalid", failing: "-" };
    rows.push(row);
    try {
      await mutate(entry, row, options, active, limits.get(entry.command));
    } catch (error) {
      row.verdict = `error: ${error.message}`;
      row.failing = "-";
    }
  }
  return rows;
}

function bodyEntries(source) {
  let body;
  try {
    body = fs.readFileSync(source === "-" ? 0 : source, "utf8");
  } catch (error) {
    fail(`cannot read ${source}: ${error.message}`);
  }
  const entries = parseBlock(body);
  if (entries === undefined) fail("the body has no mutation-sweep-v1 block");
  if (!Array.isArray(entries) || entries.length === 0 || entries.some((entry) => entry === null || typeof entry !== "object" || [...FIELDS, "verdict"].some((field) => typeof entry[field] !== "string"))) {
    fail("the mutation-sweep-v1 block is not a JSON array of entries with id, file, from, to, command and verdict");
  }
  return entries;
}

function mulberry32(seed) {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let t = state;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 2 ** 32;
  };
}

function sampleClaimed(entries, only, count, seed) {
  const wanted = only ? only.split(",") : undefined;
  if (wanted) for (const id of wanted) if (!entries.some((entry) => entry.id === id)) fail(`--only names unknown id "${id}"`);
  const pool = wanted ? entries.filter((entry) => wanted.includes(entry.id)) : entries;
  const killed = pool.filter((entry) => entry.verdict === "killed");
  const random = mulberry32(seed);
  const order = killed.map((entry) => entry.id);
  for (let i = order.length - 1; i > 0; i--) {
    const j = Math.floor(random() * (i + 1));
    [order[i], order[j]] = [order[j], order[i]];
  }
  const picked = new Set(order.slice(0, count));
  return pool.filter((entry) => entry.verdict !== "killed" || picked.has(entry.id));
}

const options = parse(process.argv.slice(2));
const verifying = options["verify-body"] !== undefined;
const allClaimed = verifying ? bodyEntries(options["verify-body"]) : [];
const claimed = verifying ? sampleClaimed(allClaimed, options.only, options.sample, options.seed) : [];
if (verifying) process.stderr.write(`mutation-sweep: seed ${options.seed}, replaying ${claimed.map((entry) => entry.id).join(",")}\n`);
const generated = options["changed-since"] !== undefined;
const list = loadList(verifying ? claimed.map(({ verdict, ...entry }) => entry) : generated ? changedMutations(options) : readList(options.list), verifying ? undefined : options.only);
if (list.length === 0) {
  process.stdout.write("mutation-sweep: no changed Rust source lines to mutate\n");
  process.exit(0);
}
if (generated) process.stderr.write(`mutation-sweep: ${list.length} mutations on changed lines of ${[...new Set(list.map((entry) => entry.file))].join(", ")}\n`);
fs.mkdirSync(SWEEP_DIR, { recursive: true });
restoreStale();
deleteStaleCaches();
const rootHash = crypto.createHash("sha1").update(options.root).digest("hex").slice(0, 8);
options.state = path.join(SWEEP_DIR, `${rootHash}-${process.pid}-${startTime(process.pid)}`);
fs.mkdirSync(path.join(options.state, "runs"), { recursive: true });
const rows = options["dry-run"] ? list.map((entry) => ({ ...entry, verdict: "not run", failing: "-" })) : await sweep(options, list);
fs.rmSync(options.state, { recursive: true, force: true });
if (verifying) {
  const lines = rows.map((row) => {
    const verdict = claimed.find((entry) => entry.id === row.id).verdict;
    return row.verdict === verdict ? `${row.id}: MATCH` : `${row.id}: DIFFERENT (claimed ${verdict}, got ${row.verdict})`;
  });
  const report = `${lines.join("\n")}\n`;
  process.stdout.write(report);
  if (options.out) fs.writeFileSync(options.out, report);
  process.exitCode = lines.some((line) => line.includes(": DIFFERENT")) ? 1 : 0;
  process.exit();
}
const output = `${table(rows)}\n${block(rows)}`;
process.stdout.write(output);
if (options.out) fs.writeFileSync(options.out, output);
const unproven = (row) => row.verdict === "survived" || row.verdict === "compile-error";
process.exitCode = rows.some((row) => row.verdict.startsWith("error:") || (options["fail-on-survivor"] && unproven(row))) ? 1 : 0;
