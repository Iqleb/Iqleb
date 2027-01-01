import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { sha256 } from "./corpus/lib.mjs";
import { classify, compareExpected, observe, runCase, singleRecord } from "./corpus/runner.mjs";

const SCRIPT = path.join(path.dirname(fileURLToPath(import.meta.url)), "corpus", "run.mjs");
const root = fs.mkdtempSync(path.join(os.tmpdir(), "corpus-run-test-"));
after(() => fs.rmSync(root, { recursive: true, force: true }));

const FORMATS = { formats: [{ acceptedExtensions: ["csv", "arrow"], allowedOutputs: ["json"] }], compressionExtensions: [] };
const FILES = { "ok.csv": "ok", "bad.csv": "bad", "boom.csv": "boom", "slow.csv": "slow", "x.stream": "stream", "skip.bin": "bin" };

let counter = 0;
const shellBins = { skip: process.platform === "win32" && "fake binaries are /bin/sh scripts, which Windows cannot spawn" };
function stub(behaviour) {
  const file = path.join(root, `cli${counter++}.sh`);
  fs.writeFileSync(
    file,
    `#!/bin/sh
case "$1" in
  formats) cat <<'EOF2'
${JSON.stringify(FORMATS)}
EOF2
  ;;
  *)
    input="$2"
    body=$(cat "$input")
${behaviour}
  ;;
esac
`,
    { mode: 0o755 },
  );
  return file;
}

const BASE = `
    case "$body" in
      bad) echo '{"results":[{"status":"failed","error":"cannot read","errorKind":"read-failed"}]}'; echo "cannot read" >&2; exit 1 ;;
      boom) echo ok; exit 0 ;;
      slow) echo ok; exit 0 ;;
      *) echo '{"results":[{"status":"converted"}]}'; exit 0 ;;
    esac`;

const HEAD = `
    case "$body" in
      bad) echo "cannot read it" >&2; echo '{"results":[{"status":"failed","error":"cannot read it","errorKind":"read-failed"}]}'; exit 1 ;;
      boom) echo "thread main panicked at x" >&2; exit 101 ;;
      slow) sleep 5; exit 0 ;;
      stream) echo changed; exit 0 ;;
      *) echo '{"results":[{"status":"converted"}]}'; exit 0 ;;
    esac`;

function setup() {
  const cache = fs.mkdtempSync(path.join(root, "cache-"));
  const files = Object.entries(FILES).map(([name, body]) => {
    const target = path.join(cache, "src", name);
    fs.mkdirSync(path.dirname(target), { recursive: true });
    fs.writeFileSync(target, body);
    return { path: name, size: body.length, sha256: sha256(body), ...(name === "x.stream" ? { ext: "arrow" } : {}) };
  });
  const manifest = path.join(cache, "manifest.json");
  fs.writeFileSync(manifest, JSON.stringify({ version: 1, sources: [{ id: "src", repo: "o/r", commit: "a".repeat(40), license: "MIT", files }] }));
  return { cache, manifest };
}

function run(...args) {
  return spawnSync(process.execPath, [SCRIPT, ...args], { encoding: "utf8", input: "" });
}

test("compare mode classifies a crash, a timeout, a message change and unchanged cases", shellBins, () => {
  const { cache, manifest } = setup();
  const out = path.join(root, "report.md");
  const result = run("--base-bin", stub(BASE), "--head-bin", stub(HEAD), "--cache", cache, "--manifest", manifest, "--timeout", "1", "--out", out);
  assert.equal(result.status, 1, result.stderr);
  const report = fs.readFileSync(out, "utf8");
  assert.match(report, /- cases: 10$/m);
  assert.match(report, /- crash or timeout: 4$/m);
  assert.match(report, /- message changed: 2$/m);
  assert.match(report, /- same: 2$/m);
  assert.match(report, /- exit code changed: 0$/m);
  assert.match(report, /- output changed: 2$/m);
  assert.match(report, /\| crash or timeout \| convert\|src\/boom\.csv\|json \|/);
  assert.match(report, /\| crash or timeout \| inspect\|src\/slow\.csv \|[^|]*\| timeout/);
  assert.match(report, /\| message changed \| convert\|src\/bad\.csv\|json \|/);
  assert.match(report, /\| output changed \| convert\|src\/x\.stream\|json \|/);
  assert.match(result.stderr, /digest: [0-9a-f]{64}/);
});

test("comparing a binary with itself is all same, exit 0, with a stable digest", shellBins, () => {
  const { cache, manifest } = setup();
  const bin = stub(BASE);
  const first = run("--base-bin", bin, "--head-bin", bin, "--cache", cache, "--manifest", manifest);
  const second = run("--base-bin", bin, "--head-bin", bin, "--cache", cache, "--manifest", manifest, "--jobs", "1");
  assert.equal(first.status, 0, first.stderr);
  assert.match(first.stdout, /- same: 10$/m);
  assert.equal(/digest: ([0-9a-f]{64})/.exec(first.stderr)[1], /digest: ([0-9a-f]{64})/.exec(second.stderr)[1]);
});

test("a file outside the cache or without a supported extension produces no case", shellBins, () => {
  const { cache, manifest } = setup();
  fs.rmSync(path.join(cache, "src", "ok.csv"));
  const result = run("--base-bin", stub(BASE), "--head-bin", stub(BASE), "--cache", cache, "--manifest", manifest);
  assert.match(result.stdout, /- cases: 8$/m);
  assert.ok(!result.stdout.includes("skip.bin"));
});

test("single mode records exit, kind and message and compares with an expectation file", shellBins, () => {
  const { cache, manifest } = setup();
  const bin = stub(BASE);
  const records = path.join(root, "records.json");
  const empty = path.join(root, "empty.json");
  fs.writeFileSync(empty, "{}");
  const recorded = run("--single", bin, "--cache", cache, "--manifest", manifest, "--out", records, "--expected", empty);
  assert.equal(recorded.status, 0, recorded.stderr);
  const data = JSON.parse(fs.readFileSync(records, "utf8"));
  assert.deepEqual(data["convert|src/bad.csv|json"], { exit: 1, kind: "read-failed", message: "cannot read" });
  assert.deepEqual(data["convert|src/ok.csv|json"], { exit: 0, kind: null, message: "" });

  const expected = path.join(root, "expected.json");
  const written = run("--single", bin, "--cache", cache, "--manifest", manifest, "--write-expected", expected, "--only", "convert|src/bad.csv|json,inspect|src/ok.csv");
  assert.equal(written.status, 0, written.stderr);
  assert.deepEqual(Object.keys(JSON.parse(fs.readFileSync(expected, "utf8"))), ["convert|src/bad.csv|json", "inspect|src/ok.csv"]);

  const same = run("--single", bin, "--cache", cache, "--manifest", manifest, "--expected", expected, "--out", records);
  assert.equal(same.status, 0, same.stderr);
  assert.match(same.stderr, /0 differ/);
  const drift = run("--single", stub(HEAD), "--cache", cache, "--manifest", manifest, "--expected", expected, "--out", records);
  assert.equal(drift.status, 1);
  assert.match(drift.stderr, /convert\|src\/bad\.csv\|json: expected 1 read-failed "cannot read", got 1 read-failed "cannot read it"/);
});

function assertUsage(args) {
  const result = run(...args);
  assert.equal(result.status, 2, `${args.join(" ")}: ${result.stderr}`);
  assert.match(result.stderr, /usage: node scripts\/corpus\/run\.mjs/);
}

test("usage errors exit 2 before any case runs", () => {
  const bin = stub(BASE);
  [
    [],
    ["--base-bin", bin],
    ["--single", bin, "--head-bin", bin],
    ["--single", bin, "--jobs", "0"],
    ["--single", bin, "--timeout", "-1"],
    ["--single", bin, "--write-expected", path.join(root, "w.json")],
    ["--bogus"],
  ].forEach(assertUsage);
});

test("an unknown --only case or an empty cache exits 2 with usage", shellBins, () => {
  const { cache, manifest } = setup();
  const bin = stub(BASE);
  assertUsage(["--single", bin, "--cache", cache, "--manifest", manifest, "--write-expected", path.join(root, "w.json"), "--only", "nope"]);
  assertUsage(["--single", bin, "--cache", path.join(root, "empty"), "--manifest", manifest]);
});

const limitBehaviour = (limit) => `
    echo '{"results":[{"status":"failed","errorKind":"sheet-too-big","error":"above the limit","detail":{"size":"16384.0 PiB","sizeLimit":"${limit}"}}]}'; exit 1`;

test("memory-derived JSON limits do not change the digest", shellBins, () => {
  const { cache, manifest } = setup();
  const digestFor = (limit) => {
    const bin = stub(limitBehaviour(limit));
    const result = run("--base-bin", bin, "--head-bin", bin, "--cache", cache, "--manifest", manifest);
    assert.match(result.stdout, /- same: 10$/m);
    return /digest: ([0-9a-f]{64})/.exec(result.stderr)[1];
  };
  assert.equal(digestFor("256.0 MiB"), digestFor("1.5 GiB"));
});

const failed = (error, over = {}) => ({
  exit: 1,
  signal: null,
  timedOut: false,
  stdout: JSON.stringify({ results: [{ status: "failed", error, errorKind: "read-failed" }] }),
  stderr: "",
  files: new Map(),
  ...over,
});
const messageOf = (error) => singleRecord(failed(error)).message;

test("the separators of a staged path read the same from Windows and Unix, escaped or literal", () => {
  [
    [String.raw`'{in}\a.csv' is bad`, "'{in}/a.csv' is bad"],
    [String.raw`'{out}\a\b c\d.csv' is bad`, "'{out}/a/b c/d.csv' is bad"],
    [String.raw`'{out}\a/b\c.csv' and '{in}/d\e.csv'`, "'{out}/a/b/c.csv' and '{in}/d/e.csv'"],
    [String.raw`"{in}\\sub\\a.csv": no`, '"{in}/sub/a.csv": no'],
    ["'{in}/sub/a.csv' is bad", "'{in}/sub/a.csv' is bad"],
  ].forEach(([raw, want]) => {
    assert.equal(messageOf(raw), want, raw);
    assert.equal(singleRecord({ ...failed(""), stdout: "", stderr: `${raw}\n` }).message, want, raw);
  });
});

test("backslashes that do not separate a staged path stay", () => {
  [
    String.raw`'{in}/a.csv' has \d at C:\x`,
    String.raw`{in}: expected \t or \\`,
    String.raw`<tmp>\x and <bin>\y and {other}\z`,
  ].forEach((raw) => assert.equal(messageOf(raw), raw));
  assert.equal(messageOf(String.raw`'{in}\a.csv' has \d`), String.raw`'{in}/a.csv' has \d`);
});

const PROGRAM = `
const fs = require("node:fs");
const path = require("node:path");
const [input, out] = process.argv.slice(2);
const mode = fs.readFileSync(input, "utf8");
const nested = path.join(out, "sheets", "a.csv");
fs.mkdirSync(path.dirname(nested));
fs.writeFileSync(nested, mode === "content" ? "changed" : "same");
const reason = mode === "message" ? "cannot read it" : "cannot read";
const error = "'" + input + "' " + reason + ", wanted '" + nested + "'";
const errorKind = mode === "kind" ? "other" : "read-failed";
console.log(JSON.stringify({ results: [{ status: "failed", error, errorKind }] }));
if (mode === "crash") process.exit(101);
if (mode === "timeout") setTimeout(() => {}, 4000);
process.exitCode = mode === "exit" ? 2 : 1;
`;

function stagedRun(mode, timeoutMs = 60000) {
  const dir = fs.mkdtempSync(path.join(root, "staged-"));
  const program = path.join(dir, "cli.cjs");
  fs.writeFileSync(program, PROGRAM);
  fs.mkdirSync(path.join(dir, "src"));
  fs.writeFileSync(path.join(dir, "src", "in.csv"), mode);
  const spec = { entry: { source: "src", path: "in.csv" }, args: [program, "{in}", "{out}"] };
  return runCase(process.execPath, spec, dir, path.join(dir, "run"), timeoutMs);
}

const WANTED = "'{in}/in.csv' cannot read, wanted '{out}/sheets/a.csv'";

test("a staged run records the pinned message on every platform and still reports each real change", async () => {
  const base = observe(await stagedRun("ok"));
  const pinned = { a: { exit: 1, kind: "read-failed", message: WANTED } };
  assert.deepEqual(compareExpected({ a: singleRecord(await stagedRun("ok")) }, pinned), []);
  for (const [mode, want] of [
    ["ok", "same"],
    ["message", "message changed"],
    ["kind", "message changed"],
    ["exit", "exit code changed"],
    ["content", "output changed"],
    ["crash", "crash or timeout"],
  ]) {
    assert.equal(classify(base, observe(await stagedRun(mode))), want, mode);
  }
  assert.equal(classify(base, observe(await stagedRun("timeout", 1000))), "crash or timeout");
  for (const mode of ["message", "kind", "exit"]) {
    assert.equal(compareExpected({ a: singleRecord(await stagedRun(mode)) }, pinned).length, 1, mode);
  }
});
