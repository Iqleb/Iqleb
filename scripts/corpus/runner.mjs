import { spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { MEMORY_DERIVED, SIZE, cachePath, entries, sha256, stagedName, targetsFor } from "./lib.mjs";
import { outputHashes } from "../output-hashes.mjs";

export const CLASSES = ["same", "output changed", "exit code changed", "message changed", "crash or timeout"];

const FIGURES = [...MEMORY_DERIVED, [new RegExp(`("sizeLimit":\\s*")${SIZE}(")`, "g"), "$1<N>$2"]];

const STAGED_PATH = /\{(?:in|out)\}[\\/][^'":\r\n]*/g;

export function normalise(text, replacements = []) {
  const forms = replacements.flatMap(([from, to]) => [[JSON.stringify(from).slice(1, -1), to], [from, to]]);
  const placed = forms.reduce((current, [from, to]) => (from ? current.replaceAll(from, to) : current), text.replaceAll("\r\n", "\n"));
  return FIGURES.reduce((current, [pattern, to]) => current.replace(pattern, to), placed);
}

export function isCrash(run) {
  return run.timedOut || run.signal !== null || run.exit === 101 || /panicked at|RUST_BACKTRACE/.test(run.stderr);
}

export function firstFailure(stdout) {
  try {
    const document = JSON.parse(stdout);
    const items = Array.isArray(document) ? document : (document.results ?? document.files ?? document.entries ?? []);
    return items.find((item) => item && (item.errorKind || item.status === "failed" || item.error)) ?? null;
  } catch {
    return null;
  }
}

export function observe(run) {
  const failure = firstFailure(run.stdout);
  const stderrLine = run.stderr.split("\n").find((line) => line.trim() !== "") ?? "";
  const message = (failure?.error ?? stderrLine).trim();
  return {
    exit: run.timedOut ? "timeout" : run.signal ? `signal ${run.signal}` : run.exit,
    crash: isCrash(run),
    kind: failure?.errorKind ?? null,
    message: message.replace(STAGED_PATH, (found) => found.replace(/\\{1,2}/g, "/")),
    stdout: sha256(run.stdout),
    outputs: [...run.files].map(([file, hash]) => `${file}:${hash}`).sort().join(","),
  };
}

export function classify(base, head) {
  if (base.crash || head.crash) return "crash or timeout";
  if (base.exit !== head.exit) return "exit code changed";
  if (base.kind !== head.kind || base.message !== head.message) return "message changed";
  if (base.stdout !== head.stdout || base.outputs !== head.outputs) return "output changed";
  return "same";
}

export function casesFor(table, entry) {
  const targets = targetsFor(table, stagedName(entry));
  if (!targets) return [];
  return [
    ...targets.map((target) => ({ id: `convert|${entry.id}|${target}`, entry, args: ["convert", "{in}", "--to", target, "--output-dir", "{out}", "--json"] })),
    { id: `inspect|${entry.id}`, entry, args: ["inspect", "{in}", "--json"] },
  ];
}

export function buildCases(manifest, cache, table, ids) {
  return entries(manifest, ids)
    .filter((entry) => fs.existsSync(cachePath(cache, entry)))
    .flatMap((entry) => casesFor(table, entry));
}

export function runCase(bin, spec, cache, root, timeoutMs) {
  const dirs = { in: path.join(root, "in"), out: path.join(root, "out") };
  fs.mkdirSync(dirs.in, { recursive: true });
  fs.mkdirSync(dirs.out);
  const staged = path.join(dirs.in, stagedName(spec.entry));
  fs.copyFileSync(cachePath(cache, spec.entry), staged);
  const args = spec.args.map((arg) => (arg === "{in}" ? staged : arg === "{out}" ? dirs.out : arg));
  const env = { PATH: process.env.PATH, HOME: root, TMPDIR: root, LC_ALL: "C" };
  return new Promise((resolve, reject) => {
    const child = spawn(bin, args, { cwd: root, env, detached: true, stdio: ["ignore", "pipe", "pipe"] });
    const captured = { stdout: [], stderr: [] };
    let timedOut = false;
    child.stdout.on("data", (chunk) => captured.stdout.push(chunk));
    child.stderr.on("data", (chunk) => captured.stderr.push(chunk));
    const timer = setTimeout(() => {
      timedOut = true;
      try {
        process.kill(-child.pid, "SIGKILL");
      } catch {}
    }, timeoutMs);
    child.on("error", (error) => {
      clearTimeout(timer);
      reject(error);
    });
    child.on("close", (exit, signal) => {
      clearTimeout(timer);
      const replacements = [[path.resolve(bin), "<bin>"], [dirs.in, "{in}"], [dirs.out, "{out}"], [root, "<tmp>"]];
      const text = (name) => normalise(Buffer.concat(captured[name]).toString("utf8"), replacements);
      const files = outputHashes(dirs.out);
      fs.rmSync(root, { recursive: true, force: true });
      resolve({ exit, signal, timedOut, stdout: text("stdout"), stderr: text("stderr"), files });
    });
  });
}

export function summarise(results) {
  const counts = Object.fromEntries(CLASSES.map((name) => [name, 0]));
  for (const result of results) counts[result.class]++;
  return counts;
}

export function renderReport({ results, counts, digest }) {
  const lines = ["# Corpus differential", "", `- cases: ${results.length}`, ...CLASSES.map((name) => `- ${name}: ${counts[name]}`), `- digest: ${digest}`, ""];
  const differing = results.filter((result) => result.class !== "same").sort((a, b) => CLASSES.indexOf(b.class) - CLASSES.indexOf(a.class) || (a.id < b.id ? -1 : 1));
  if (differing.length > 0) lines.push("| class | case | base | head |", "| --- | --- | --- | --- |");
  for (const result of differing.slice(0, 1000)) {
    const cell = (side) => `${side.exit}${side.kind ? ` ${side.kind}` : ""} ${side.message}`.replaceAll("|", "\\|").slice(0, 160);
    lines.push(`| ${result.class} | ${result.id} | ${cell(result.base)} | ${cell(result.head)} |`);
  }
  return `${lines.join("\n")}\n`;
}

export function digestOf(results) {
  const lines = results.map((result) => `${result.id}|${result.class}|${JSON.stringify(result.base)}|${JSON.stringify(result.head)}`).sort();
  return sha256(lines.join("\n"));
}

export function singleRecord(run) {
  const seen = observe(run);
  return { exit: seen.exit, kind: seen.kind, message: seen.message };
}

export function compareExpected(actual, expected) {
  const problems = [];
  for (const [id, want] of Object.entries(expected)) {
    const got = actual[id];
    if (!got) problems.push(`${id}: not run (file missing from the cache or no such case)`);
    else if (got.exit !== want.exit || got.kind !== want.kind || got.message !== want.message) {
      problems.push(`${id}: expected ${want.exit} ${want.kind ?? "-"} ${JSON.stringify(want.message)}, got ${got.exit} ${got.kind ?? "-"} ${JSON.stringify(got.message)}`);
    }
  }
  return problems;
}
