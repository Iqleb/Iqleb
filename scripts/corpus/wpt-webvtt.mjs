import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";
import { MANIFEST, cachePath, defaultCache, entries, readManifest } from "./lib.mjs";

const USAGE = `usage: node scripts/corpus/wpt-webvtt.mjs --bin <iqleb> [--cache <dir>]

Replays the WebVTT file-parsing tests of the web platform test suite pinned as
the wpt-webvtt source in scripts/corpus/manifest.json (fetch it first with
node scripts/corpus/fetch.mjs --source wpt-webvtt). Each support/*.test file is
decoded to a WebVTT file and its cue count from \`iqleb inspect --json\` is compared with
the test's assert_equals(cues.length, N); each support/*.vtt file is a signature
test that a browser rejects, so Iqleb must refuse it. A difference must be listed
in EXPLAINED with its reason; an unlisted difference, or a listed one that no
longer differs, exits 1.`;

export const EXPLAINED = {
  arrows: "a timing line that does not parse is refused with its line; a browser drops that cue and goes on",
  nulls: "a NUL joined to the end time is refused as a timing line; a browser reads it as an unknown setting",
  "timings-60": "seconds of 60 or more are refused; a browser drops that cue and goes on",
  "timings-eof": "a timing line with no end time is refused; a browser drops that cue and goes on",
  "timings-garbage": "a timing line with text before the start time is refused; a browser drops that cue and goes on",
  "timings-too-long": "a timestamp with extra colons is refused; a browser drops that cue and goes on",
  "timings-too-short": "a timestamp with a one-digit hour is refused; a browser drops that cue and goes on",
  "whitespace-chars": "a timing line padded with vertical tabs is refused, as WebVTT does not count it as whitespace; a browser drops that cue and goes on",
};

const ESCAPES = { a: "\x07", b: "\b", f: "\f", n: "\n", r: "\r", t: "\t", v: "\v", 0: "\0", "\\": "\\", "'": "'", '"': '"', "\n": "" };

export function decodeTest(text) {
  const at = text.indexOf("\n===\n");
  if (at < 0) throw new Error("no === line");
  const head = text.slice(0, at);
  const body = text.slice(at + 5);
  const count = /assert_equals\(cues\.length,\s*(\d+)/.exec(head);
  const vtt = body.replace(/\\(x[0-9a-fA-F]{2}|u[0-9a-fA-F]{4}|U[0-9a-fA-F]{8}|[abfnrtv0\\'"\n])/g, (_, code) =>
    code.length > 1 ? String.fromCodePoint(parseInt(code.slice(1), 16)) : ESCAPES[code],
  );
  return { cues: count ? Number(count[1]) : null, vtt };
}

export function classify(results, explained = EXPLAINED) {
  const problems = [];
  for (const result of results) {
    const differs = result.signature ? result.cues !== null : result.expected !== null && result.cues !== result.expected;
    const reason = explained[result.name];
    if (result.crashed) problems.push(`${result.name}: the run ended on a signal, timed out or panicked`);
    else if (differs && !reason) problems.push(`${result.name}: unexplained difference (WPT ${result.signature ? "refuses" : result.expected}, Iqleb ${result.cues ?? "refuses"})`);
    else if (!differs && reason) problems.push(`${result.name}: listed as different but no longer differs`);
  }
  const names = new Set(results.map((result) => result.name));
  for (const name of Object.keys(explained)) if (!names.has(name)) problems.push(`${name}: listed as different but not in the corpus`);
  return problems;
}

function inspectCues(bin, file) {
  const run = spawnSync(bin, ["inspect", "--json", file], { stdio: ["ignore", "pipe", "pipe"], encoding: "utf8", timeout: 60_000, env: { PATH: process.env.PATH ?? "" } });
  const crashed = run.error !== undefined || run.signal !== null || run.status === 101 || (run.stderr ?? "").includes("panicked");
  if (run.status !== 0) return { cues: null, crashed };
  return { cues: JSON.parse(run.stdout).subtitle.cues, crashed };
}

function replay({ manifest, cache, bin }) {
  const scratch = fs.mkdtempSync(path.join(os.tmpdir(), "wpt-webvtt-"));
  try {
    return entries(manifest, ["wpt-webvtt"]).map((entry) => {
      const bytes = fs.readFileSync(cachePath(cache, entry));
      const name = path.basename(entry.path).replace(/\.(test|vtt)$/, "");
      const signature = entry.path.endsWith(".vtt");
      const file = path.join(scratch, `${name}.vtt`);
      let expected = null;
      if (signature) fs.writeFileSync(file, bytes);
      else {
        const decoded = decodeTest(bytes.toString("utf8"));
        expected = decoded.cues;
        fs.writeFileSync(file, decoded.vtt, "utf8");
      }
      return { name: signature ? `${name}.vtt` : name, signature, expected, ...inspectCues(bin, file) };
    });
  } finally {
    fs.rmSync(scratch, { recursive: true, force: true });
  }
}

function main(argv) {
  let values;
  try {
    ({ values } = parseArgs({ args: argv, options: { bin: { type: "string" }, cache: { type: "string" } } }));
    if (!values.bin) throw new Error("--bin is required");
  } catch (error) {
    console.error(`wpt-webvtt: ${error.message.split("\n")[0]}\n${USAGE}`);
    return 2;
  }
  const results = replay({ manifest: readManifest(MANIFEST), cache: values.cache ?? defaultCache(), bin: values.bin });
  for (const result of results) console.log(`${result.name}\t${result.signature ? "refuse" : result.expected ?? "-"}\t${result.cues ?? "refused"}`);
  const problems = classify(results);
  for (const problem of problems) console.error(problem);
  console.log(`${results.length} files, ${problems.length} problems`);
  return problems.length === 0 ? 0 : 1;
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) process.exit(main(process.argv.slice(2)));
