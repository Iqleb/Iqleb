import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { after, test } from "node:test";
import { main, parseLog } from "./sweep-evidence.mjs";

const scratch = mkdtempSync(join(tmpdir(), "sweep-evidence-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

const sha256 = (data) => createHash("sha256").update(data).digest("hex");
const git = (cwd, ...args) => execFileSync("git", ["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false", "-c", "core.autocrlf=false", "-c", "core.hooksPath=/dev/null", ...args], { cwd, encoding: "utf8" }).trim();

const suite = (body) => `import assert from "node:assert/strict";\nimport { test } from "node:test";\n${body}\n`;
const RED = suite(`test("holds", () => {});\ntest("breaks", () => assert.equal(1, 2));`);
let count = 0;

function repository(baseline, candidate, extra = {}) {
  const cwd = join(scratch, `repo-${count++}`);
  execFileSync("git", ["init", "--quiet", cwd]);
  const commit = (files) => {
    for (const [name, body] of Object.entries(files)) {
      mkdirSync(dirname(join(cwd, name)), { recursive: true });
      writeFileSync(join(cwd, name), body);
    }
    git(cwd, "add", "-A");
    git(cwd, "commit", "--quiet", "--allow-empty", "-m", "c");
    return git(cwd, "rev-parse", "HEAD");
  };
  const first = commit({ "a.test.mjs": baseline });
  return { cwd, first, second: () => commit({ "a.test.mjs": candidate, ...extra }) };
}

function record(cwd, options = [], deps = {}) {
  const out = join(scratch, `out-${count++}`);
  const lines = [];
  const code = main(["record", "--out", out, "--owner", "owner-a", ...options, "--", process.execPath, "--test", "--test-reporter=tap", "a.test.mjs"], { cwd, print: (line) => lines.push(line), ...deps });
  assert.equal(code, 0, lines.join("\n"));
  const file = join(out, "evidence.json");
  return { out, file, pin: `${file}@${sha256(readFileSync(file))}` };
}

function compare(repo, baseline, candidate, deps = {}, extra = []) {
  const lines = [];
  const code = main(["compare", "--baseline", baseline.pin, "--baseline-commit", repo.first, "--candidate", candidate.pin, "--candidate-commit", git(repo.cwd, "rev-parse", "HEAD"), ...extra], { cwd: repo.cwd, print: (line) => lines.push(line), ...deps });
  return { code, out: lines.join("\n") };
}

function attribute(before, after, extra) {
  const repo = repository(before, after, extra);
  const baseline = record(repo.cwd);
  repo.second();
  return { repo, baseline, candidate: record(repo.cwd) };
}

test("an identical failure matches the baseline and stays blocked", () => {
  const { repo, baseline, candidate } = attribute(RED, RED, { "notes.txt": "x" });
  const { code, out } = compare(repo, baseline, candidate);
  assert.equal(code, 3, out);
  assert.match(out, /VERDICT baseline\nFAILURE baseline: breaks/);
  assert.match(out, /PROVENANCE candidate [0-9a-f]{40} on /);
  assert.match(out, /OWNER owner-a: .*revert/);
  assert.match(out, /ESCALATE/);
  assert.match(out, /BLOCKED no release/);
});

test("the same test with another cause is a regression", () => {
  const { repo, baseline, candidate } = attribute(RED, RED.replace("assert.equal(1, 2)", "assert.equal(1, 3)"));
  const { code, out } = compare(repo, baseline, candidate);
  assert.equal(code, 1, out);
  assert.match(out, /FAILURE changed cause: breaks/);
});

test("a new failure is a regression and a passing candidate is clear", () => {
  const worse = attribute(RED, RED.replace(`test("holds", () => {});`, `test("holds", () => assert.fail("now"));`));
  const worsened = compare(worse.repo, worse.baseline, worse.candidate);
  assert.equal(worsened.code, 1, worsened.out);
  assert.match(worsened.out, /FAILURE new: holds/);
  const fixed = attribute(RED, RED.replace("assert.equal(1, 2)", "{}"));
  const clear = compare(fixed.repo, fixed.baseline, fixed.candidate);
  assert.equal(clear.code, 0, clear.out);
  assert.doesNotMatch(clear.out, /BLOCKED/);
});

test("removed verification is incomplete", () => {
  const { repo, baseline, candidate } = attribute(RED, suite(`test("breaks", () => assert.equal(1, 2));`));
  const { code, out } = compare(repo, baseline, candidate);
  assert.equal(code, 4, out);
  assert.match(out, /did not run holds/);
});

test("a test file that crashes is broken verification", () => {
  const { repo, baseline, candidate } = attribute(RED, `throw new Error("broken");\n`);
  const { code, out } = compare(repo, baseline, candidate);
  assert.equal(code, 4, out);
  assert.match(out, /without a cause/);
});

test("runs that disagree are flaky", () => {
  const marker = JSON.stringify(join(scratch, "flaky-marker"));
  const flaky = suite(`import { existsSync, writeFileSync } from "node:fs";\ntest("holds", () => {});\ntest("breaks", () => { const seen = existsSync(${marker}); writeFileSync(${marker}, ""); assert.ok(seen); });`);
  const { repo, baseline, candidate } = attribute(RED, flaky);
  const { code, out } = compare(repo, baseline, candidate);
  assert.equal(code, 4, out);
  assert.match(out, /candidate: flaky/);
});

test("a changed file named by a matching failure is overlap", () => {
  const body = suite(`test("breaks", () => assert.fail("see helper.mjs"));`);
  const repo = repository(body, body, { "helper.mjs": "1;\n" });
  const baseline = record(repo.cwd);
  repo.second();
  const { code, out } = compare(repo, baseline, record(repo.cwd));
  assert.equal(code, 4, out);
  assert.match(out, /overlap: breaks .*helper\.mjs/);
});

test("stale, tampered, unpinned and single-run evidence is incomplete", () => {
  const repo = repository(RED, RED);
  const baseline = record(repo.cwd);
  repo.second();
  const candidate = record(repo.cwd);
  const stale = compare(repo, baseline, candidate, { now: () => Date.now() + 25 * 3_600_000 });
  assert.equal(stale.code, 4);
  assert.match(stale.out, /baseline: expired/);
  const unpinned = compare(repo, { pin: `${baseline.file}@${"0".repeat(64)}` }, candidate);
  assert.equal(unpinned.code, 4);
  assert.match(unpinned.out, /pinned digest/);
  const single = record(repo.cwd);
  const shortened = JSON.parse(readFileSync(single.file, "utf8"));
  shortened.runs.pop();
  writeFileSync(single.file, JSON.stringify(shortened));
  const once = compare(repo, baseline, { pin: single.file + "@" + sha256(readFileSync(single.file)) });
  assert.equal(once.code, 4);
  assert.match(once.out, /exactly 2 runs/);
  writeFileSync(join(candidate.out, "run-1.log"), "edited");
  const tampered = compare(repo, baseline, candidate);
  assert.equal(tampered.code, 4);
  assert.match(tampered.out, /changed after the run/);
  rmSync(join(candidate.out, "run-1.log"));
  assert.match(compare(repo, baseline, candidate).out, /run-1\.log is missing/);
});

test("evidence from a dirty checkout or an unrelated history is incomplete", () => {
  const repo = repository(RED, RED);
  writeFileSync(join(repo.cwd, "stray.txt"), "x");
  const dirty = record(repo.cwd);
  const { code, out } = compare(repo, dirty, dirty);
  assert.equal(code, 4);
  assert.match(out, /dirty or moved/);
  rmSync(join(repo.cwd, "stray.txt"));
  const baseline = record(repo.cwd);
  git(repo.cwd, "checkout", "--quiet", "--orphan", "other");
  git(repo.cwd, "commit", "--quiet", "-m", "other");
  assert.match(compare(repo, baseline, record(repo.cwd)).out, /not an ancestor/);
});

test("critical failures are called out even when they match the baseline", () => {
  const critical = RED.replace(`"breaks"`, `"overwrite keeps the file"`);
  const { repo, baseline, candidate } = attribute(critical, critical);
  const { code, out } = compare(repo, baseline, candidate);
  assert.equal(code, 3, out);
  assert.match(out, /CRITICAL candidate overwrite keeps the file/);
});

const cargoLog = (tail) => [
  "     Running tests/a.rs (target/debug/deps/a-0123456789abcdef.exe)",
  "",
  "running 2 tests",
  "test holds ... ok",
  "test breaks ... FAILED",
  "",
  "failures:",
  "",
  "---- breaks stdout ----",
  "thread 'breaks' panicked at tests/a.rs:2:5:",
  "boom",
  "",
  "",
  "failures:",
  "    breaks",
  "",
  tail,
].join("\n");

test("libtest output is attributed per binary and refuses incomplete reports", () => {
  const found = parseLog(cargoLog("test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s"));
  assert.deepEqual(found.problems, []);
  assert.deepEqual([...found.failures.keys()], ["a tests/a.rs :: breaks"]);
  assert.match(found.failures.get("a tests/a.rs :: breaks")[0], /boom/);
  assert.notDeepEqual(parseLog(cargoLog("error: process didn't exit successfully")).problems, []);
});

test("a failed preflight step without a parser and unknown output are incomplete", () => {
  const pass = cargoLog("test result: FAILED. 1 passed; 1 failed; 0 ignored;");
  assert.match(parseLog(`${pass}\n=== preflight summary\nFAIL  test\nFAIL  clippy\n`).problems.join(), /step clippy/);
  assert.match(parseLog("something failed\n").problems.join(), /no executed test/);
});

test("output inside the checkout and a reused output directory are refused", () => {
  const repo = repository(RED, RED);
  const run = (out) => main(["record", "--out", out, "--owner", "o", "--", process.execPath, "--version"], { cwd: repo.cwd, print: () => {} });
  assert.equal(run(join(repo.cwd, "inside")), 2);
  assert.equal(run(record(repo.cwd).out), 2);
});

const tap = (body, totals) => ["TAP version 13", ...body, ...Object.entries({ tests: 0, suites: 0, pass: 0, fail: 0, cancelled: 0, skipped: 0, todo: 0, ...totals }).map(([name, value]) => `# ${name} ${value}`), ""].join("\n");
const ok = (number, name) => [`ok ${number} - ${name}`, "  ---", "  type: 'test'", "  ..."];
const probe = (repo, out, options = []) => main(["record", "--out", out, "--owner", "o", ...options, "--", process.execPath, "--version"], { cwd: repo.cwd, print: () => {} });

test("a TAP report that misses a planned result is incomplete", () => {
  assert.deepEqual(parseLog(tap([...ok(1, "a"), "1..1"], { tests: 1, pass: 1 })).problems, []);
  assert.notDeepEqual(parseLog(tap([...ok(1, "a"), "1..2"], { tests: 2, pass: 2 })).problems, []);
  assert.notDeepEqual(parseLog(tap([...ok(1, "a"), "1..1"], { tests: 2, pass: 2 })).problems, []);
  assert.notDeepEqual(parseLog(tap([...ok(1, "a")], { tests: 1, pass: 1 })).problems, []);
});

test("nested tests, suites, skips and todos are counted as Node counts them", () => {
  const nested = suite(`import { describe, it } from "node:test";
test("parent", async (t) => { await t.test("leaf", () => assert.equal(1, 2)); await t.test("fine", () => {}); });
describe("group", () => { it("inner", () => assert.equal(3, 4)); it.skip("left out"); it.todo("later", () => assert.fail("t")); });`);
  const { repo, baseline, candidate } = attribute(nested, nested, { "notes.txt": "x" });
  const { code, out } = compare(repo, baseline, candidate);
  assert.equal(code, 3, out);
  assert.match(out, /FAILURE baseline: parent > leaf/);
  assert.match(out, /FAILURE baseline: group > inner/);
  assert.doesNotMatch(out, /FAILURE [a-z ]+: (parent|group)\n/);
});

test("another working directory is not comparable", () => {
  const repo = repository(RED, RED, { "sub/a.test.mjs": RED });
  const baseline = record(repo.cwd);
  repo.second();
  const { code, out } = compare(repo, baseline, record(join(repo.cwd, "sub")));
  assert.equal(code, 4, out);
  assert.match(out, /directory differs/);
});

test("test environment differences are compared without storing values", () => {
  const repo = repository(RED, RED);
  const before = process.env.RUST_TEST_THREADS;
  try {
    process.env.RUST_TEST_THREADS = "1";
    const baseline = record(repo.cwd);
    repo.second();
    process.env.RUST_TEST_THREADS = "value-that-must-not-be-stored";
    const candidate = record(repo.cwd);
    assert.doesNotMatch(readFileSync(candidate.file, "utf8"), /value-that-must-not-be-stored/);
    const { code, out } = compare(repo, baseline, candidate);
    assert.equal(code, 4, out);
    assert.match(out, /env differs/);
  } finally {
    if (before === undefined) delete process.env.RUST_TEST_THREADS;
    else process.env.RUST_TEST_THREADS = before;
  }
});

test("an existing output path is never written into", () => {
  const repo = repository(RED, RED);
  const planted = join(scratch, "planted");
  mkdirSync(planted);
  writeFileSync(join(planted, "run-1.log"), "keep");
  assert.equal(probe(repo, planted), 2);
  const link = join(scratch, "link");
  symlinkSync(planted, link, "junction");
  assert.equal(probe(repo, link), 2);
  assert.equal(readFileSync(join(planted, "run-1.log"), "utf8"), "keep");
});

test("a git status failure stops recording", () => {
  const repo = repository(RED, RED);
  writeFileSync(join(repo.cwd, ".git", "index"), "broken");
  assert.equal(probe(repo, join(scratch, "no-status")), 2);
});

test("the number of runs cannot be raised", () => {
  assert.equal(probe(repository(RED, RED), join(scratch, "many"), ["--runs", "3"]), 2);
});

test("privacy and release failures are escalated", () => {
  for (const name of ["privacy of the report", "release_blocker", "data loss on save"]) {
    const critical = RED.replace(`"breaks"`, JSON.stringify(name));
    const { repo, baseline, candidate } = attribute(critical, critical);
    const { out } = compare(repo, baseline, candidate);
    assert.match(out, new RegExp(`CRITICAL candidate ${name}`));
    assert.match(out, /ESCALATE NOW/);
  }
});

test("every libtest failure needs a matching id and a cause", () => {
  const log = cargoLog("test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s");
  for (const broken of [
    log.replace("---- breaks stdout ----", "---- other stdout ----"),
    log.replace("    breaks", "    other"),
    log.replace("thread 'breaks' panicked at tests/a.rs:2:5:\nboom\n", ""),
    log.replace("1 passed; 1 failed; 0 ignored", "1 passed; 1 failed; 1 ignored"),
    `${log}\nerror: could not execute process`,
  ]) assert.notDeepEqual(parseLog(broken).problems, [], broken);
  assert.deepEqual(parseLog(`${log}\nerror: test failed, to rerun pass \`--test a\``).problems, []);
});
