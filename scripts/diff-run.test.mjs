import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { outputHashes } from "./output-hashes.mjs";

const SCRIPT = path.join(path.dirname(fileURLToPath(import.meta.url)), "diff-run.mjs");
const root = fs.mkdtempSync(path.join(os.tmpdir(), "diff-run-test-"));
const input = path.join(root, "a.txt");
fs.writeFileSync(input, "alpha\n");
let counter = 0;
const shellBins = { skip: process.platform === "win32" && "fake binaries are /bin/sh scripts, which Windows cannot spawn" };

after(() => fs.rmSync(root, { recursive: true, force: true }));

function makeBin(options = {}) {
  const { code = 0, out = "out", err = "err", byte = "x", extra = false, hang = false, leak = false, echoStdin = false, crlf = false, nested = false, selfKill = 0, sleep = 0 } = options;
  const file = path.join(root, `bin${counter++}.sh`);
  const lines = ["#!/bin/sh", `cat "$1" > "$2/o.txt"`, `printf '${byte}' >> "$2/o.txt"`];
  if (nested) lines.push(`mkdir "$2/sub"`, `echo "n$$" | head -c 1 > "$2/sub/n.txt"`, `printf '${byte}' >> "$2/sub/n.txt"`);
  if (selfKill) lines.push(`kill -${selfKill} $$`);
  if (extra) lines.push(`echo extra > "$2/extra.txt"`);
  if (leak) lines.push(`echo "$0 $1 $2 $PWD" >&2`);
  if (hang) lines.push("sleep 30");
  if (sleep) lines.push(`sleep ${sleep}`);
  if (echoStdin) lines.push("cat");
  else lines.push(crlf ? `printf '${out}\\r\\n'` : `echo '${out}'`);
  lines.push(`echo '${err}' >&2`, `exit ${code}`);
  fs.writeFileSync(file, lines.join("\n") + "\n", { mode: 0o755 });
  return file;
}

function run(oldBin, newBin, cases, extra = [], env = {}, cwd = root) {
  const casesFile = path.join(root, `cases${counter++}.json`);
  const reportFile = path.join(root, `report${counter++}.md`);
  fs.writeFileSync(casesFile, JSON.stringify(cases));
  const result = spawnSync(
    process.execPath,
    [SCRIPT, "--old", oldBin, "--new", newBin, "--cases", casesFile, "--out", reportFile, ...extra],
    { encoding: "utf8", input: "", timeout: 60000, cwd, env: { ...process.env, ...env } },
  );
  const report = fs.existsSync(reportFile) ? fs.readFileSync(reportFile, "utf8") : "";
  return { status: result.status, stdout: result.stdout, stderr: result.stderr, report };
}

const caseOf = (id, extra = {}) => ({ id, args: ["{in}/a.txt", "{out}"], inputs: { "a.txt": input }, ...extra });

test("identical binaries report every case same and exit 0", shellBins, () => {
  const a = makeBin();
  const b = makeBin();
  const result = run(a, b, [caseOf("c1"), caseOf("c2"), caseOf("c3")]);
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.report, /same: 3/);
  assert.match(result.report, /different: 0/);
  assert.match(result.report, /timeout: 0/);
});

const VARIANTS = [
  ["exit code", { code: 3 }, /\| c1 \| different \| exit code \|/],
  ["stdout", { out: "changed" }, /\| c1 \| different \| stdout \|/],
  ["stderr", { err: "changed" }, /\| c1 \| different \| stderr \|/],
  ["output file byte", { byte: "y" }, /\| c1 \| different \| files \|/],
  ["extra output file", { extra: true }, /\| c1 \| different \| files \|/],
];

for (const [name, change, pattern] of VARIANTS) {
  test(`a change only in ${name} is reported different with that field`, shellBins, () => {
    const result = run(makeBin(), makeBin(change), [caseOf("c1")]);
    assert.equal(result.status, 1);
    assert.doesNotMatch(result.stderr, /usage:/);
    assert.match(result.report, /different: 1/);
    assert.match(result.report, pattern);
  });
}

test("the excerpt names the differing lines and the extra file", shellBins, () => {
  const stdout = run(makeBin(), makeBin({ out: "changed" }), [caseOf("c1")]).report;
  assert.match(stdout, /-out/);
  assert.match(stdout, /\+changed/);
  const files = run(makeBin(), makeBin({ extra: true }), [caseOf("c1")]).report;
  assert.match(files, /-extra\.txt absent/);
  assert.match(files, /\+extra\.txt [0-9a-f]{64}/);
});

test("excerpts stop after twenty differing lines", shellBins, () => {
  const many = (prefix) => {
    const file = path.join(root, `many${counter++}.sh`);
    const body = Array.from({ length: 40 }, (_, i) => `echo ${prefix}${i}`).join("\n");
    fs.writeFileSync(file, `#!/bin/sh\n${body}\n`, { mode: 0o755 });
    return file;
  };
  const { report } = run(many("a"), many("b"), [{ id: "c1", args: [] }]);
  const lines = report.split("\n").filter((line) => /^[-+](a|b)\d+$/.test(line));
  assert.equal(lines.length, 20);
});

test("carriage returns are normalised", shellBins, () => {
  const result = run(makeBin({ crlf: true }), makeBin(), [caseOf("c1")]);
  assert.equal(result.status, 0, result.report);
});

test("a hanging binary is killed at the timeout and reported timeout", shellBins, () => {
  const started = Date.now();
  const result = run(makeBin(), makeBin({ hang: true }), [caseOf("c1")], ["--timeout", "0.5"]);
  assert.ok(Date.now() - started < 20000);
  assert.equal(result.status, 1);
  assert.match(result.report, /timeout: 1/);
  assert.match(result.report, /\| c1 \| timeout \|  \|/);
});

test("expect differs fails when the case does not differ and passes when it does", shellBins, () => {
  const same = run(makeBin(), makeBin(), [caseOf("c1", { expect: "differs" })]);
  assert.equal(same.status, 1);
  assert.match(same.report, /\| c1 \| same \|/);
  const differs = run(makeBin(), makeBin({ code: 1 }), [caseOf("c1", { expect: "differs" })]);
  assert.equal(differs.status, 0, differs.report);
  assert.match(differs.report, /different: 1/);
});

test("ignore excludes listed output files from the hash comparison", shellBins, () => {
  const result = run(makeBin(), makeBin({ byte: "y" }), [caseOf("c1", { ignore: ["o.txt"] })]);
  assert.equal(result.status, 0, result.report);
});

test("stdin is delivered from a string or a file and is closed otherwise", shellBins, () => {
  const stdinFile = path.join(root, "stdin.txt");
  fs.writeFileSync(stdinFile, "hello");
  const echo = makeBin({ echoStdin: true });
  const fixed = makeBin({ out: "hello\\c" });
  const cases = [
    caseOf("string", { stdin: "hello" }),
    caseOf("file", { stdin: stdinFile }),
    caseOf("closed", { stdin: null, expect: "differs" }),
  ];
  const result = run(echo, fixed, cases);
  assert.equal(result.status, 0, result.report);
  assert.match(result.report, /same: 2/);
  assert.match(result.report, /different: 1/);
});

test("directory inputs are copied recursively", shellBins, () => {
  const dir = path.join(root, "tree");
  fs.mkdirSync(path.join(dir, "sub"), { recursive: true });
  fs.writeFileSync(path.join(dir, "sub", "n.txt"), "nested");
  const bin = path.join(root, "tree.sh");
  fs.writeFileSync(bin, `#!/bin/sh\ncp "$1/sub/n.txt" "$2/n.txt"\n`, { mode: 0o755 });
  const result = run(bin, bin, [{ id: "c1", args: ["{in}/tree", "{out}"], inputs: { tree: dir } }]);
  assert.equal(result.status, 0, result.report);
  assert.match(result.report, /same: 1/);
});

test("parallel jobs give the same verdicts and cases never share directories", shellBins, () => {
  const cases = Array.from({ length: 6 }, (_, i) => caseOf(`c${i}`));
  const result = run(makeBin(), makeBin({ code: 2 }), cases, ["--jobs", "3"]);
  assert.equal(result.status, 1);
  assert.match(result.report, /different: 6/);
  const same = run(makeBin(), makeBin(), cases, ["--jobs", "3"]);
  assert.equal(same.status, 0);
  assert.match(same.report, /same: 6/);
});

test("missing required arguments exit 2 with usage", () => {
  const result = spawnSync(process.execPath, [SCRIPT], { encoding: "utf8", input: "" });
  assert.equal(result.status, 2);
  assert.match(result.stderr, /usage:/);
});

test("placeholders replace the temp directories, the binary and the working directory", shellBins, () => {
  const { report } = run(makeBin({ leak: true }), makeBin(), [caseOf("c1")]);
  assert.match(report, /<bin> \{in\}\/a\.txt \{out\} <tmp>/);
});

test("output files in subdirectories are hashed", shellBins, () => {
  const result = run(makeBin({ nested: true }), makeBin({ nested: true, byte: "y" }), [caseOf("c1")]);
  assert.equal(result.status, 1);
  assert.match(result.report, /sub\/n\.txt/);
});

test("a different killing signal is a different exit code", shellBins, () => {
  const result = run(makeBin({ selfKill: 9 }), makeBin({ selfKill: 15 }), [caseOf("c1")]);
  assert.match(result.report, /\| c1 \| different \| exit code[^|]*\|/);
});

test("the environment is minimal", shellBins, () => {
  const leaked = path.join(root, "probe-check.sh");
  fs.writeFileSync(leaked, '#!/bin/sh\necho "probe=${DIFF_RUN_PROBE-unset}"\n', { mode: 0o755 });
  const fixed = path.join(root, "probe-fixed.sh");
  fs.writeFileSync(fixed, '#!/bin/sh\necho "probe=unset"\n', { mode: 0o755 });
  const result = run(leaked, fixed, [{ id: "c1", args: [] }], [], { DIFF_RUN_PROBE: "1" });
  assert.equal(result.status, 0, result.report);
});

test("temp directories are removed unless kept, and kept ones hold raw output", shellBins, () => {
  const tmp = fs.mkdtempSync(path.join(root, "tmp-"));
  const gone = run(makeBin(), makeBin({ err: "changed" }), [caseOf("c1")], [], { TMPDIR: tmp });
  assert.doesNotMatch(gone.report, /kept:/);
  assert.deepEqual(fs.readdirSync(tmp), []);
  const kept = run(makeBin(), makeBin({ err: "changed" }), [caseOf("c1")], ["--keep"], { TMPDIR: tmp });
  const dir = /kept: (\S+)/.exec(kept.report)[1];
  assert.match(fs.readFileSync(path.join(dir, "new", "raw.stderr"), "utf8"), /changed/);
  assert.match(fs.readFileSync(path.join(dir, "old", "raw.stdout"), "utf8"), /out/);
});

test("unread large stdin does not crash", shellBins, () => {
  const bin = path.join(root, "noread.sh");
  fs.writeFileSync(bin, "#!/bin/sh\nexit 0\n", { mode: 0o755 });
  const result = run(bin, bin, [{ id: "c1", args: [], stdin: "x".repeat(5_000_000) }]);
  assert.equal(result.status, 0, result.stderr + result.report);
  assert.match(result.report, /same: 1/);
});

const relative = (bin) => `./${path.basename(bin)}`;

test("relative binary paths resolve against the invoking directory and are normalised", shellBins, () => {
  const same = run(relative(makeBin()), relative(makeBin()), [caseOf("c1")]);
  assert.equal(same.status, 0, same.stderr + same.report);
  assert.match(same.report, /same: 1/);
  const shown = run(relative(makeBin({ leak: true })), relative(makeBin()), [caseOf("c1")]);
  assert.match(shown.report, /-<bin> \{in\}\/a\.txt/);
});

test("a binary that cannot be started aborts the run with exit 2 naming it", shellBins, () => {
  const tmp = fs.mkdtempSync(path.join(root, "tmp-"));
  const missing = run(makeBin(), path.join(root, "absent.sh"), [caseOf("c1")], [], { TMPDIR: tmp });
  assert.equal(missing.status, 2);
  assert.deepEqual(fs.readdirSync(tmp), []);
  assert.match(missing.stderr, /absent\.sh/);
  const plain = path.join(root, "plain.txt");
  fs.writeFileSync(plain, "#!/bin/sh\n", { mode: 0o644 });
  const denied = run(plain, plain, [caseOf("c1")]);
  assert.equal(denied.status, 2);
  assert.match(denied.stderr, /plain\.txt/);
  assert.equal(denied.report, "");
});

test("jobs run cases in parallel and rows keep input order", shellBins, () => {
  const cases = Array.from({ length: 4 }, (_, i) => caseOf(`c${i}`));
  const started = Date.now();
  const result = run(makeBin({ sleep: 1 }), makeBin({ sleep: 1, code: 1 }), cases, ["--jobs", "4"]);
  assert.ok(Date.now() - started < 6000, `took ${Date.now() - started}ms`);
  const order = [0, 1, 2, 3].map((i) => result.report.indexOf(`| c${i} |`));
  assert.deepEqual(order, [...order].sort((a, b) => a - b));
  assert.ok(order[0] > 0);
});

test("the excerpt lists only the lines that differ", shellBins, () => {
  const lines = (word) => {
    const file = path.join(root, `lines${counter++}.sh`);
    fs.writeFileSync(file, `#!/bin/sh\nprintf 'same\\n${word}\\n'\n`, { mode: 0o755 });
    return file;
  };
  const { report } = run(lines("old"), lines("new"), [{ id: "c1", args: [] }]);
  assert.ok(report.includes("```diff\n@@ stdout\n-old\n+new\n```"), report);
});

function invoke(args, cwd = root) {
  const result = spawnSync(process.execPath, [SCRIPT, ...args], { encoding: "utf8", input: "", timeout: 60000, cwd });
  return { status: result.status, stdout: result.stdout, stderr: result.stderr };
}

function writeCases(content) {
  const file = path.join(root, `cases${counter++}.json`);
  fs.writeFileSync(file, typeof content === "string" ? content : JSON.stringify(content));
  return file;
}

function markerBin() {
  const marker = path.join(root, `marker${counter++}`);
  const bin = path.join(root, `marker${counter++}.sh`);
  fs.writeFileSync(bin, `#!/bin/sh\ntouch "${marker}"\n`, { mode: 0o755 });
  return { bin, marker };
}

function assertUsageError(result, pattern) {
  assert.equal(result.status, 2, result.stdout + result.stderr);
  const [message] = result.stderr.split("\n");
  assert.match(message, /^diff-run: /);
  assert.match(message, pattern);
  assert.match(result.stderr, /usage: node scripts\/diff-run\.mjs/);
  assert.equal(result.stdout, "");
  assert.doesNotMatch(result.stderr, /\n\s+at /);
}

const bin = makeBin();
const base = (cases) => ["--old", bin, "--new", bin, "--cases", cases];

for (const [what, cases, pattern] of [
  ["an empty cases list", writeCases([]), /empty/],
  ["a missing cases file", path.join(root, "nope.json"), /nope\.json/],
  ["a cases path that is a directory", root, /cannot read/],
  ["an empty cases file", writeCases(""), /JSON/],
  ["a cases file that is not JSON", writeCases("{nope"), /JSON/],
  ["a cases file that is not a list", writeCases({ id: "a", args: [] }), /list/],
]) {
  test(`${what} exits 2 and says so`, () => assertUsageError(invoke(base(cases)), pattern));
}

for (const value of ["abc", "0", "-1", "", "5s", "Infinity", "NaN"]) {
  test(`--timeout ${JSON.stringify(value)} exits 2 naming the option`, () => {
    assertUsageError(invoke([...base(writeCases([caseOf("c1")])), "--timeout", value]), /--timeout/);
  });
}

for (const value of ["abc", "0", "-1", "", "1.5", "2x"]) {
  test(`--jobs ${JSON.stringify(value)} exits 2 naming the option`, () => {
    assertUsageError(invoke([...base(writeCases([caseOf("c1")])), "--jobs", value]), /--jobs/);
  });
}

test("a case without an args list exits 2 naming its position", () => {
  assertUsageError(invoke(base(writeCases([caseOf("c1"), { id: "c2" }]))), /case 2/);
  assertUsageError(invoke(base(writeCases([null]))), /case 1/);
});

const locked = fs.mkdtempSync(path.join(root, "locked-"));
const cannotLock = process.platform === "win32" || process.getuid() === 0;
if (!cannotLock) fs.chmodSync(locked, 0o500);

for (const [where, out, skip] of [
  ["in a missing directory", path.join(root, "missing", "x", "r.md"), false],
  ["that is a directory", root, false],
  ["below a regular file", path.join(input, "r.md"), false],
  ["in an unwritable directory", path.join(locked, "r.md"), cannotLock],
]) {
  test(`an --out ${where} exits 2 before any case runs`, { skip }, () => {
    const { bin: marked, marker } = markerBin();
    const cases = writeCases([{ id: "a", args: [] }]);
    assertUsageError(invoke(["--old", marked, "--new", marked, "--cases", cases, "--out", out]), /--out/);
    assert.equal(fs.existsSync(marker), false);
  });
}

test("host-memory figures in limit and requirement lines are not differences", shellBins, () => {
  const a = makeBin({ out: "limit is 3415 MiB", err: "requires 414 MiB" });
  const b = makeBin({ out: "limit is 3414 MiB", err: "requires 427 MiB" });
  const same = run(a, b, [caseOf("c1")]);
  assert.equal(same.status, 0, same.stderr);
  const other = makeBin({ out: "size is 3414 MiB", err: "requires 427 MiB" });
  assert.equal(run(a, other, [caseOf("c1")]).status, 1);
});

const MEMORY_PHRASES = [
  ["pipeline batch requires 301 MiB; limit is 256 MiB", "pipeline batch requires 302 MiB; limit is 257 MiB"],
  ["SQLite column 'b' requires more than the 64 MiB limit", "SQLite column 'b' requires more than the 65 MiB limit"],
  ["close other apps, or set IQLEB_MEMORY_BUDGET_MB to 256 or more", "close other apps, or set IQLEB_MEMORY_BUDGET_MB to 257 or more"],
  ["raise the limit to about 1200 column chunks", "raise the limit to about 1201 column chunks"],
  ["is 9000 column chunks; about 1200 fit", "is 9000 column chunks; about 1201 fit"],
  ["above the 385 MiB that can be decoded at once", "above the 386 MiB that can be decoded at once"],
  ["cells (~3.0 GiB) — above the 3.3 GiB safety limit", "cells (~3.0 GiB) — above the 3.4 GiB safety limit"],
  ["expands to over 66.8 MiB when decompressed", "expands to over 67.1 MiB when decompressed"],
  ["a sheet that spans 9 cells, above the limit of 12,345,678 cells", "a sheet that spans 9 cells, above the limit of 12,345,679 cells"],
];

for (const [first, second] of MEMORY_PHRASES) {
  test(`memory-derived figure is not a difference: ${first}`, shellBins, () => {
    const result = run(makeBin({ err: first }), makeBin({ err: second }), [caseOf("c1")]);
    assert.equal(result.status, 0, result.report);
  });
}

test("a fixed limit that changes is still a difference", shellBins, () => {
  const result = run(
    makeBin({ err: "larger than the 16.0 MiB safety limit" }),
    makeBin({ err: "larger than the 17.0 MiB safety limit" }),
    [caseOf("c1")],
  );
  assert.equal(result.status, 1);
});

const digestOf = (result) => /^- digest: ([0-9a-f]{64})$/m.exec(result.report)?.[1];

test("the digest ignores case order and --jobs", shellBins, () => {
  const a = makeBin();
  const cases = [caseOf("c1"), caseOf("c2"), caseOf("c3")];
  const digest = digestOf(run(a, a, cases));
  assert.ok(digest);
  assert.equal(digestOf(run(a, a, [...cases].reverse(), ["--jobs", "3"])), digest);
  assert.notEqual(digestOf(run(a, a, cases.slice(1))), digest);
});

for (const [name, change] of [["exit code", { code: 3 }], ["stdout", { out: "changed" }], ["stderr", { err: "changed" }], ["output file", { byte: "y" }]]) {
  test(`the digest changes with ${name} on either side`, shellBins, () => {
    const a = makeBin();
    const base = digestOf(run(a, a, [caseOf("c1")]));
    assert.notEqual(digestOf(run(makeBin(change), a, [caseOf("c1")])), base);
    assert.notEqual(digestOf(run(a, makeBin(change), [caseOf("c1")])), base);
  });
}

test("the digest changes with a timeout", shellBins, () => {
  const a = makeBin();
  assert.notEqual(digestOf(run(a, makeBin({ hang: true }), [caseOf("c1")], ["--timeout", "1"])), digestOf(run(a, a, [caseOf("c1")])));
});

test("the digest tells a timeout from a binary that kills itself", shellBins, () => {
  const a = makeBin({ hang: true });
  const b = makeBin({ selfKill: 9 });
  assert.notEqual(digestOf(run(a, a, [caseOf("c1")], ["--timeout", "1"])), digestOf(run(b, b, [caseOf("c1")])));
});

test("output hashes cover empty files and partial final reads in nested directories", () => {
  const dir = fs.mkdtempSync(path.join(root, "outputs-"));
  fs.mkdirSync(path.join(dir, "sub"));
  const bytes = Buffer.concat([Buffer.alloc(131072, 0xab), Buffer.from("tail")]);
  fs.writeFileSync(path.join(dir, "empty"), "");
  fs.writeFileSync(path.join(dir, "sub", "data"), bytes);
  fs.writeFileSync(path.join(dir, "sub", "ignored"), "skip");
  assert.deepEqual(outputHashes(dir, ["sub/ignored"]), new Map([
    ["empty", createHash("sha256").digest("hex")],
    ["sub/data", createHash("sha256").update(bytes).digest("hex")],
  ]));
});
