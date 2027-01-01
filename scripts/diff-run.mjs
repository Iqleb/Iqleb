import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { parseArgs } from "node:util";
import { MEMORY_DERIVED, pool, sha256 } from "./corpus/lib.mjs";
import { outputHashes } from "./output-hashes.mjs";

const USAGE = `usage: node scripts/diff-run.mjs --old OLD_BIN --new NEW_BIN --cases cases.json [options]

Runs every case against both binaries in fresh temp {in}/{out} directories and
compares exit code, stdout, stderr and the SHA-256 of every file created in {out}.
The report carries a digest: the SHA-256 of the sorted per-case lines of id and both sides' outcomes.
Cases whose old exit code is 0 and new exit code is not are counted as "new refusals"
and listed under "Converted before, refused now" with fixture, damage tag and the first
stderr line of the new run, at most 50 of them.
Exits 1 on any unexpected difference, timeout, or "expect": "differs" case that is same.

  --out <file>      write the Markdown report there (default: stdout)
  --timeout <sec>   per-run limit (default 120)
  --jobs <n>        cases run in parallel (default 1)
  --keep            keep the temp directories and list them for differing cases

Case: { id, args (with {in} and {out}), inputs: { name: file-or-dir }, stdin: string | file | null,
        expect: "differs", ignore: [relative output paths] }`;

const FIELDS = ["exit code", "stdout", "stderr", "files"];
const EXCERPT_LINES = 20;
const REFUSAL_LISTING_CAP = 50;
const SENTENCE_LIMIT = 120;
const DAMAGE_TAG = /~(cut\d+|flip\d+x\d+)$/;
const cell = (text) => text.replace(/\|/g, "\\|").replace(/\r?\n/g, "↵");

function runOnce(bin, spec, root, timeoutMs) {
  const dirs = { in: path.join(root, "in"), out: path.join(root, "out") };
  fs.mkdirSync(dirs.in, { recursive: true });
  fs.mkdirSync(dirs.out);
  for (const [name, source] of Object.entries(spec.inputs ?? {})) {
    fs.cpSync(source, path.join(dirs.in, name), { recursive: true });
  }
  const args = spec.args.map((arg) => arg.replaceAll("{in}", dirs.in).replaceAll("{out}", dirs.out));
  const stdin = spec.stdin == null ? null : fs.existsSync(spec.stdin) ? fs.readFileSync(spec.stdin) : spec.stdin;
  const env = { PATH: process.env.PATH, HOME: root, TMPDIR: root, LC_ALL: "C" };
  return new Promise((resolve, reject) => {
    const child = spawn(bin, args, { cwd: root, env, detached: true, stdio: [stdin == null ? "ignore" : "pipe", "pipe", "pipe"] });
    const captured = { stdout: [], stderr: [] };
    let timedOut = false;
    let failed = false;
    child.stdout.on("data", (chunk) => captured.stdout.push(chunk));
    child.stderr.on("data", (chunk) => captured.stderr.push(chunk));
    if (stdin != null) child.stdin.on("error", () => {}).end(stdin);
    const timer = setTimeout(() => {
      timedOut = true;
      process.kill(-child.pid, "SIGKILL");
    }, timeoutMs);
    child.on("error", (error) => {
      clearTimeout(timer);
      failed = true;
      reject(error);
    });
    child.on("close", (code, signal) => {
      if (failed) return;
      clearTimeout(timer);
      const text = (name) => Buffer.concat(captured[name]).toString("utf8");
      const normalise = (value) =>
        MEMORY_DERIVED.reduce(
          (current, [pattern, to]) => current.replace(pattern, to),
          value
            .replaceAll(path.resolve(bin), "<bin>")
            .replaceAll(dirs.in, "{in}")
            .replaceAll(dirs.out, "{out}")
            .replaceAll(root, "<tmp>")
            .replaceAll("\r\n", "\n"),
        );
      const files = outputHashes(dirs.out, spec.ignore);
      resolve({
        timedOut,
        "exit code": signal ? `signal ${signal}` : String(code),
        stdout: normalise(text("stdout")),
        stderr: normalise(text("stderr")),
        rawStdout: text("stdout"),
        rawStderr: text("stderr"),
        files,
      });
    });
  });
}

function outcome(run) {
  const files = [...run.files].map(([file, hash]) => `${file}:${hash}`).sort().join(",");
  return [run.timedOut ? "timeout" : run["exit code"], sha256(run.stdout), sha256(run.stderr), files].join("|");
}

function lineDiff(oldLines, newLines) {
  const out = [];
  for (let i = 0; i < Math.max(oldLines.length, newLines.length); i++) {
    if (oldLines[i] === newLines[i]) continue;
    if (oldLines[i] !== undefined) out.push(`-${oldLines[i]}`);
    if (newLines[i] !== undefined) out.push(`+${newLines[i]}`);
  }
  return out;
}

function fileLines(files, paths) {
  return paths.map((file) => `${file} ${files.get(file) ?? "absent"}`);
}

function compare(oldRun, newRun) {
  const paths = [...new Set([...oldRun.files.keys(), ...newRun.files.keys()])].sort();
  const view = (run, field) =>
    field === "files" ? fileLines(run.files, paths) : run[field].split("\n");
  const differing = FIELDS.filter((field) => view(oldRun, field).join("\n") !== view(newRun, field).join("\n"));
  const excerpt = differing.flatMap((field) => [
    `@@ ${field}`,
    ...lineDiff(view(oldRun, field), view(newRun, field)).slice(0, EXCERPT_LINES),
  ]);
  return { differing, excerpt };
}

async function runCase(spec, options, bins) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "diff-run-"));
  const runs = [];
  try {
    for (const bin of bins) {
      const dir = path.join(root, runs.length === 0 ? "old" : "new");
      runs.push(await runOnce(bin, spec, dir, options.timeoutMs));
    }
  } catch (error) {
    fs.rmSync(root, { recursive: true, force: true });
    throw error;
  }
  const [oldRun, newRun] = runs;
  const timedOut = oldRun.timedOut || newRun.timedOut;
  const { differing, excerpt } = timedOut ? { differing: [], excerpt: [] } : compare(oldRun, newRun);
  const status = timedOut ? "timeout" : differing.length ? "different" : "same";
  if (options.keep) {
    runs.forEach((run, i) => {
      const dir = path.join(root, i === 0 ? "old" : "new");
      fs.writeFileSync(path.join(dir, "raw.stdout"), run.rawStdout);
      fs.writeFileSync(path.join(dir, "raw.stderr"), run.rawStderr);
    });
  } else {
    fs.rmSync(root, { recursive: true, force: true });
  }
  const failed = status === "timeout" || (status === "different") !== (spec.expect === "differs");
  const refused = !timedOut && oldRun["exit code"] === "0" && newRun["exit code"] !== "0";
  const sentence = newRun.stderr.split("\n").find((row) => row.trim() !== "")?.trim() ?? "";
  const line = [spec.id, outcome(oldRun), outcome(newRun)].join("\t");
  return { id: spec.id, line, status, fields: differing, excerpt, failed, refused, sentence, kept: options.keep ? root : null };
}

function report(results) {
  const count = (status) => results.filter((result) => result.status === status).length;
  const lines = [
    "# Differential report",
    "",
    `- same: ${count("same")}`,
    `- different: ${count("different")}`,
    `- timeout: ${count("timeout")}`,
    `- unexpected: ${results.filter((result) => result.failed).length}`,
    `- new refusals: ${results.filter((result) => result.refused).length}`,
    `- digest: ${sha256(results.map((result) => result.line).sort().join("\n"))}`,
  ];
  const rows = results.filter((result) => result.status !== "same" || result.failed);
  if (rows.length) {
    lines.push("", "| case | status | field | expected |", "| --- | --- | --- | --- |");
    for (const row of rows) {
      lines.push(`| ${cell(row.id)} | ${row.status} | ${row.fields.join(", ")} | ${row.failed ? "no" : "yes"} |`);
    }
    for (const row of rows.filter((result) => result.excerpt.length || result.kept)) {
      lines.push("", `### ${cell(row.id)}`);
      if (row.kept) lines.push("", `kept: ${row.kept}`);
      if (row.excerpt.length) lines.push("", "```diff", ...row.excerpt, "```");
    }
  }
  const refusals = results.filter((result) => result.refused).sort((a, b) => (a.id < b.id ? -1 : 1));
  if (refusals.length) {
    lines.push("", "## Converted before, refused now", "", "| case | fixture | damage | head sentence |", "| --- | --- | --- | --- |");
    for (const row of refusals.slice(0, REFUSAL_LISTING_CAP)) {
      const parts = row.id.split("|");
      const subject = parts.length < 2 ? row.id : (parts[0] === "convert" ? parts.slice(1, -1) : parts.slice(1)).join("|");
      const tag = DAMAGE_TAG.exec(subject);
      const sentence = row.sentence.length > SENTENCE_LIMIT ? `${row.sentence.slice(0, SENTENCE_LIMIT)}…` : row.sentence;
      lines.push(`| ${cell(row.id)} | ${cell(tag ? subject.slice(0, tag.index) : subject)} | ${tag ? tag[1] : "-"} | ${cell(sentence)} |`);
    }
    if (refusals.length > REFUSAL_LISTING_CAP) lines.push("", `${refusals.length - REFUSAL_LISTING_CAP} more not listed`);
  }
  return `${lines.join("\n")}\n`;
}

function usageError(message) {
  console.error(`diff-run: ${message}\n${USAGE}`);
  return 2;
}

async function main() {
  let values;
  try {
    ({ values } = parseArgs({
      options: {
        old: { type: "string" },
        new: { type: "string" },
        cases: { type: "string" },
        out: { type: "string" },
        timeout: { type: "string", default: "120" },
        jobs: { type: "string", default: "1" },
        keep: { type: "boolean", default: false },
      },
    }));
  } catch (error) {
    return usageError(error.message.split("\n")[0]);
  }
  if (!values.old || !values.new || !values.cases) {
    console.error(USAGE);
    return 2;
  }
  const timeout = Number(values.timeout);
  if (!Number.isFinite(timeout) || timeout <= 0) {
    return usageError("--timeout must be a positive number of seconds");
  }
  const jobs = Number(values.jobs);
  if (!Number.isInteger(jobs) || jobs < 1) {
    return usageError("--jobs must be a positive integer");
  }
  let specs;
  try {
    specs = JSON.parse(fs.readFileSync(values.cases, "utf8"));
  } catch (error) {
    return usageError(error instanceof SyntaxError ? `${values.cases} is not valid JSON` : `cannot read ${values.cases}: ${error.message}`);
  }
  if (!Array.isArray(specs)) return usageError(`${values.cases} must hold a list of cases`);
  if (specs.length === 0) return usageError(`${values.cases} is an empty list: nothing to compare`);
  const malformed = specs.findIndex((spec) => !Array.isArray(spec?.args));
  if (malformed >= 0) return usageError(`case ${malformed + 1} in ${values.cases} needs an args list`);
  if (values.out) {
    const parent = path.dirname(path.resolve(values.out));
    try {
      if (!fs.statSync(parent).isDirectory()) throw new Error(`${parent} is not a directory`);
      fs.accessSync(parent, fs.constants.W_OK);
      if (fs.existsSync(values.out)) {
        if (fs.statSync(values.out).isDirectory()) throw new Error("it is a directory");
        fs.accessSync(values.out, fs.constants.W_OK);
      }
    } catch (error) {
      return usageError(`--out ${values.out} cannot be written: ${error.message}`);
    }
  }
  const options = { timeoutMs: timeout * 1000, keep: values.keep };
  const bins = [values.old, values.new].map((bin) => path.resolve(bin));
  let results;
  try {
    results = await pool(specs, jobs, (spec) => runCase(spec, options, bins));
  } catch (error) {
    console.error(`diff-run: ${error.message}`);
    return 2;
  }
  const text = report(results);
  if (values.out) fs.writeFileSync(values.out, text);
  else process.stdout.write(text);
  return results.some((result) => result.failed) ? 1 : 0;
}

process.exitCode = await main();
