import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { forkMergeCheck, judge, parsePrHeads, parsePrList, parseTestOutput, run } from "./fork-merge-check.mjs";

const SCRIPT = path.join(path.dirname(fileURLToPath(import.meta.url)), "fork-merge-check.mjs");
const root = fs.mkdtempSync(path.join(os.tmpdir(), "fork-merge-check-test-"));
const skip = process.platform === "win32" && "the test command is run with sh -c";
const env = { ...process.env, GIT_AUTHOR_NAME: "t", GIT_AUTHOR_EMAIL: "t@invalid", GIT_COMMITTER_NAME: "t", GIT_COMMITTER_EMAIL: "t@invalid", GIT_CONFIG_GLOBAL: os.devNull, GIT_CONFIG_SYSTEM: os.devNull };
const OK = `echo "test result: ok. 3 passed; 0 failed"`;
let counter = 0;

after(() => fs.rmSync(root, { recursive: true, force: true }));

const git = (cwd, ...args) => execFileSync("git", args, { cwd, env, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim();

function makeFork(prs) {
  const dir = path.join(root, `fork${counter++}`);
  fs.mkdirSync(dir);
  git(dir, "init", "--quiet", "-b", "iqleb-orc09");
  fs.writeFileSync(path.join(dir, "snapshot.txt"), ["a", "b", "c", "d", "e", "f", "g"].join("\n") + "\n");
  git(dir, "add", ".");
  git(dir, "commit", "--quiet", "-m", "base");
  for (const [number, files] of Object.entries(prs)) {
    git(dir, "checkout", "--quiet", "-b", `pr${number}`, "iqleb-orc09");
    for (const [name, content] of Object.entries(files)) fs.writeFileSync(path.join(dir, name), content);
    git(dir, "add", ".");
    git(dir, "commit", "--quiet", "-m", `pr ${number}`);
    git(dir, "update-ref", `refs/pull/${number}/head`, "HEAD");
    git(dir, "checkout", "--quiet", "iqleb-orc09");
    git(dir, "branch", "--quiet", "-D", `pr${number}`);
  }
  return dir;
}

const snapshot = (dir) => ({
  branches: git(dir, "branch", "--all"),
  refs: git(dir, "for-each-ref"),
  status: git(dir, "status", "--porcelain=v1", "--branch"),
  worktrees: git(dir, "worktree", "list", "--porcelain"),
  scratch: fs.readdirSync(os.tmpdir()).filter((name) => name.startsWith("fork-merge-check-") && !name.includes("test-")),
});

function makeClone(prs) {
  const origin = makeFork(prs);
  const clone = path.join(root, `clone${counter++}`);
  git(root, "clone", "--quiet", origin, clone);
  return { origin, clone };
}

function check(dir, prs, testCmd = OK, extra = []) {
  const before = snapshot(dir);
  const list = prs === null ? [] : ["--prs", prs];
  const result = spawnSync(process.execPath, [SCRIPT, "--fork", dir, ...list, "--test-cmd", testCmd, ...extra], { encoding: "utf8", input: "", timeout: 60000, env });
  assert.deepEqual(snapshot(dir), before);
  return result;
}

test("merges the heads in PR-number order and prints the merged tree and the verdict", { skip }, () => {
  const dir = makeFork({ 12: { "c.txt": "12\n" }, 7: { "a.txt": "7\n" }, 8: { "b.txt": "8\n" } });
  const order = path.join(root, "order.txt");
  const result = check(dir, "12,7,8", `git log --first-parent --format=%s > ${order}; ${OK}`);
  assert.equal(result.status, 0, result.stderr);
  const subjects = fs.readFileSync(order, "utf8").trim().split("\n");
  assert.deepEqual(subjects, ["fork-merge-check: merge #12", "fork-merge-check: merge #8", "fork-merge-check: merge #7", "base"]);
  const lines = result.stdout.trim().split("\n");
  const tree = lines[0].replace("merged tree ", "");
  assert.match(tree, /^[0-9a-f]{40}$/);
  assert.match(lines[1], /^FORK MERGE CHECK: pass [0-9a-f]{40} 3 PRs 3 tests$/);
});

test("the merged tree id equals the tree of the PR heads merged by hand", { skip }, () => {
  const dir = makeFork({ 7: { "a.txt": "7\n" }, 8: { "b.txt": "8\n" } });
  git(dir, "checkout", "--quiet", "--detach", "iqleb-orc09");
  git(dir, "merge", "--quiet", "--no-edit", "refs/pull/7/head", "refs/pull/8/head");
  const expected = git(dir, "rev-parse", "HEAD^{tree}");
  git(dir, "checkout", "--quiet", "iqleb-orc09");
  const result = check(dir, "7,8");
  assert.equal(result.stdout.split("\n")[0], `merged tree ${expected}`);
});

test("a conflicting pair names both PR numbers and the files and exits 1", { skip }, () => {
  const dir = makeFork({
    7: { "snapshot.txt": "a\nseven\nc\nd\ne\nf\ng\n" },
    8: { "b.txt": "8\n" },
    9: { "snapshot.txt": "a\nnine\nc\nd\ne\nf\ng\n" },
  });
  const result = check(dir, "7,8,9");
  assert.equal(result.status, 1);
  assert.match(result.stdout, /^CONFLICT #9 with the merge of #7 #8: snapshot\.txt$/m);
  assert.match(result.stdout, /^CONFLICT PAIR #7 #9: snapshot\.txt$/m);
  assert.doesNotMatch(result.stdout, /CONFLICT PAIR #8/);
  assert.match(result.stdout, /^FORK MERGE CHECK: fail [0-9a-f]{40} 2 PRs 0 tests$/m);
});

test("a PR that conflicts with the base alone is reported before the cumulative merge", { skip }, () => {
  const dir = makeFork({ 7: { "snapshot.txt": "a\nseven\nc\nd\ne\nf\ng\n" } });
  git(dir, "commit", "--quiet", "--allow-empty", "-m", "noop");
  fs.writeFileSync(path.join(dir, "snapshot.txt"), "a\nbase\nc\nd\ne\nf\ng\n");
  git(dir, "commit", "--quiet", "-am", "move base");
  const result = check(dir, "7");
  assert.equal(result.status, 1);
  assert.match(result.stdout, /^CONFLICT #7 with iqleb-orc09: snapshot\.txt$/m);
});

test("a failing run on the merged head names the first PR whose prefix breaks the tests", { skip }, () => {
  const dir = makeFork({ 7: { "a.txt": "7\n" }, 8: { "fix_8.txt": "8\n" }, 9: { "fix_9.txt": "9\n" }, 10: { "d.txt": "10\n" } });
  const both = `if [ -e fix_8.txt ] && [ -e fix_9.txt ]; then echo "test snapshot::schema ... FAILED"; echo "test result: FAILED. 2 passed; 1 failed"; exit 101; fi; ${OK}`;
  const result = check(dir, "7,8,9,10", both);
  assert.equal(result.status, 1);
  assert.match(result.stdout, /^TESTS failed: snapshot::schema$/m);
  assert.match(result.stdout, /^FIRST BAD PREFIX #9 \(merged #7 #8 #9\)$/m);
  assert.match(result.stdout, /^FORK MERGE CHECK: fail [0-9a-f]{40} 4 PRs 3 tests$/m);
});

test("the first prefix that breaks is found when the first PR is the culprit", { skip }, () => {
  const dir = makeFork({ 7: { "bad.txt": "x\n" }, 8: { "b.txt": "8\n" }, 9: { "c.txt": "9\n" } });
  const result = check(dir, "7,8,9", `if [ -e bad.txt ]; then echo "test t ... FAILED"; exit 101; fi; ${OK}`);
  assert.equal(result.status, 1);
  assert.match(result.stdout, /^FIRST BAD PREFIX #7 \(merged #7\)$/m);
});

test("a failing base is reported without bisecting", { skip }, () => {
  const dir = makeFork({ 7: { "a.txt": "7\n" } });
  const result = check(dir, "7", `echo "test t ... FAILED"; exit 101`);
  assert.equal(result.status, 1);
  assert.doesNotMatch(result.stdout, /FIRST BAD PREFIX/);
  assert.match(result.stdout, /^FORK MERGE CHECK: fail /m);
});

test("expected failures pass and any other failing test fails the check", { skip }, () => {
  const dir = makeFork({ 7: { "a.txt": "7\n" } });
  const expected = `echo "     Running tests/alltypes_test.rs (target/debug/deps/alltypes_test-0123456789abcdef)"; echo "test test_alltypes ... FAILED"; echo "test reader::test_lzo ... FAILED"; echo "test result: FAILED. 4 passed; 2 failed"; exit 101`;
  assert.equal(check(dir, "7", expected).status, 0);
  const other = `echo "test reader::test_orc ... FAILED"; echo "test result: FAILED. 4 passed; 1 failed"; exit 101`;
  const result = check(dir, "7", other);
  assert.equal(result.status, 1);
  assert.match(result.stdout, /TESTS failed: reader::test_orc/);
});

test("a test run that fails without any failing test line counts as broken", { skip }, () => {
  const dir = makeFork({ 7: { "a.txt": "7\n" } });
  const result = check(dir, "7", `echo "error[E0432]: unresolved import"; exit 101`);
  assert.equal(result.status, 1);
  assert.match(result.stdout, /^TESTS the test run did not complete$/m);
});

test("a hanging test run is killed at the timeout, with stdin closed, and everything is cleaned", { skip }, () => {
  const dir = makeFork({ 7: { "a.txt": "7\n" } });
  const started = Date.now();
  const result = check(dir, "7", "sleep 30", ["--timeout", "2"]);
  assert.equal(result.status, 1);
  assert.ok(Date.now() - started < 20000);
  assert.match(result.stdout, /^TESTS timed out$/m);
  assert.equal(check(dir, "7", `cat > /dev/null; ${OK}`).status, 0);
});

test("a PR ref that cannot be found exits 2 and leaves the clone unchanged", { skip }, () => {
  const dir = makeFork({ 7: { "a.txt": "7\n" } });
  const result = check(dir, "7,99");
  assert.equal(result.status, 2);
  assert.match(result.stderr, /fork-merge-check: git fetch/);
});

test("PR heads are fetched from the remote and the base falls back to the remote branch", { skip }, () => {
  const origin = makeFork({ 7: { "a.txt": "7\n" }, 8: { "b.txt": "8\n" } });
  const clone = path.join(root, `clone${counter++}`);
  git(root, "clone", "--quiet", origin, clone);
  git(clone, "checkout", "--quiet", "--detach");
  git(clone, "branch", "--quiet", "-D", "iqleb-orc09");
  const result = check(clone, "7,8");
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.stdout, /FORK MERGE CHECK: pass [0-9a-f]{40} 2 PRs 3 tests/);
});

test("--prs-file and --base are honoured and bad input exits 2", { skip }, () => {
  const dir = makeFork({ 7: { "a.txt": "7\n" } });
  git(dir, "branch", "release");
  const list = path.join(root, "prs.json");
  fs.writeFileSync(list, "[7]");
  const result = spawnSync(process.execPath, [SCRIPT, "--fork", dir, "--prs-file", list, "--base", "release", "--test-cmd", OK], { encoding: "utf8", input: "", env });
  assert.equal(result.status, 0, result.stderr);
  for (const args of [[], ["--fork", dir, "--prs", "x"], ["--fork", dir, "--prs", "7", "--prs-file", list], ["--fork", dir, "--prs", "7", "--timeout", "0"], ["--fork", root, "--prs", "7"]]) {
    assert.equal(spawnSync(process.execPath, [SCRIPT, ...args], { encoding: "utf8", input: "", env }).status, 2, args.join(" "));
  }
});

test("without a PR list every PR head of the remote is merged in PR-number order", { skip }, () => {
  const { clone } = makeClone({ 12: { "c.txt": "12\n" }, 7: { "a.txt": "7\n" }, 8: { "b.txt": "8\n" } });
  const order = path.join(root, "order-default.txt");
  const result = check(clone, null, `git log --first-parent --format=%s > ${order}; ${OK}`);
  assert.equal(result.status, 0, result.stderr);
  assert.deepEqual(fs.readFileSync(order, "utf8").trim().split("\n"), ["fork-merge-check: merge #12", "fork-merge-check: merge #8", "fork-merge-check: merge #7", "base"]);
  assert.match(result.stdout, /^FORK MERGE CHECK: pass [0-9a-f]{40} 3 PRs 3 tests$/m);
});

test("without a PR list and without PRs on the remote the base alone is tested", { skip }, () => {
  const { clone } = makeClone({});
  const result = check(clone, null);
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.stdout, /^FORK MERGE CHECK: pass [0-9a-f]{40} 0 PRs 3 tests$/m);
  const failing = check(clone, null, `echo "test t ... FAILED"; exit 101`);
  assert.equal(failing.status, 1);
  assert.match(failing.stdout, /^FORK MERGE CHECK: fail [0-9a-f]{40} 0 PRs 0 tests$/m);
});

test("without a PR list a conflicting head names the PR and the files and exits 1", { skip }, () => {
  const { clone } = makeClone({
    7: { "snapshot.txt": "a\nseven\nc\nd\ne\nf\ng\n" },
    8: { "b.txt": "8\n" },
    9: { "snapshot.txt": "a\nnine\nc\nd\ne\nf\ng\n" },
  });
  const result = check(clone, null);
  assert.equal(result.status, 1);
  assert.match(result.stdout, /^CONFLICT #9 with the merge of #7 #8: snapshot\.txt$/m);
  assert.match(result.stdout, /^CONFLICT PAIR #7 #9: snapshot\.txt$/m);
  assert.match(result.stdout, /^FORK MERGE CHECK: fail [0-9a-f]{40} 2 PRs 0 tests$/m);
});

test("without a PR list a head that the base already contains is skipped and not counted", { skip }, () => {
  const { origin, clone } = makeClone({ 7: { "a.txt": "7\n" }, 8: { "b.txt": "8\n" } });
  git(origin, "merge", "--quiet", "--no-edit", "refs/pull/7/head");
  git(clone, "fetch", "--quiet", "origin", "iqleb-orc09:iqleb-orc09", "--update-head-ok");
  const result = check(clone, null);
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.stdout, /^SKIP #7: already in iqleb-orc09$/m);
  assert.match(result.stdout, /^FORK MERGE CHECK: pass [0-9a-f]{40} 1 PRs 3 tests$/m);
});

test("without a PR list and without a remote exits 2 and leaves the clone unchanged", { skip }, () => {
  const dir = makeFork({ 7: { "a.txt": "7\n" } });
  const result = check(dir, null);
  assert.equal(result.status, 2);
  assert.match(result.stderr, /fork-merge-check: git ls-remote/);
});

test("parsePrHeads keeps the head refs of pull requests, sorted and without duplicates", () => {
  const sha = "a".repeat(40);
  const text = [`${sha}\trefs/pull/12/head`, `${sha}\trefs/pull/7/head`, `${sha}\trefs/pull/7/merge`, `${sha}\trefs/pull/9/merge`, `${sha}\trefs/heads/pull/3/head`, `${sha}\trefs/pull/7/head`, ""].join("\n");
  assert.deepEqual(parsePrHeads(text), [7, 12]);
  assert.deepEqual(parsePrHeads(""), []);
});

test("parsePrList sorts, deduplicates and rejects invalid numbers", () => {
  assert.deepEqual(parsePrList("12, 7,8,7"), [7, 8, 12]);
  for (const bad of ["", "0", "-1", "1.5", "a", "7,,x"]) assert.throws(() => parsePrList(bad), /invalid PR list/);
});

test("parseTestOutput attributes failures to their target and sums the counts", () => {
  const output = [
    "     Running unittests src/lib.rs (target/debug/deps/orc_rust-aa)",
    "test a::ok ... ok",
    "test a::bad ... FAILED",
    "test result: FAILED. 5 passed; 1 failed; 0 ignored",
    "     Running tests/alltypes_test.rs (target/debug/deps/alltypes_test-bb)",
    "test result: ok. 2 passed; 0 failed",
    "error: test failed, to rerun pass `--test alltypes_test`",
  ].join("\n");
  const { failed, total } = parseTestOutput(output);
  assert.deepEqual(failed, [{ name: "a::bad", target: "lib" }, { name: "alltypes_test", target: "alltypes_test" }]);
  assert.equal(total, 8);
});

const forkOutput = (basicFailures) =>
  [
    "     Running unittests src/lib.rs (/work/fork-replay/target/debug/deps/orc_rust-b58d42211784eb18)",
    "test result: ok. 176 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.55s",
    "     Running tests/basic/main.rs (/work/fork-replay/target/debug/deps/basic-bb31ba529d535471)",
    ...basicFailures.map((name) => `test ${name} ... FAILED`),
    `test result: FAILED. ${134 - basicFailures.length} passed; ${basicFailures.length} failed; 3 ignored; 0 measured; 0 filtered out; finished in 2.90s`,
    "error: test failed, to rerun pass `--test basic`",
    "     Running tests/bin/main.rs (/work/fork-replay/target/debug/deps/bin-b8a885d2900cb967)",
    "test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s",
    "     Running tests/integration/main.rs (/work/fork-replay/target/debug/deps/integration-64d190b6e6a9a180)",
    "test test_lzo ... FAILED",
    "test result: FAILED. 29 passed; 1 failed; 4 ignored; 0 measured; 0 filtered out; finished in 3.37s",
    "error: test failed, to rerun pass `--test integration`",
    "     Running tests\\row_selection\\main.rs (target\\debug\\deps\\row_selection-222f019753d1a20f.exe)",
    "test later ... FAILED",
    "error: 2 targets failed:",
    "    `--test basic`",
    "    `--test integration`",
  ].join("\n");

test("the allowed failures of targets laid out as tests/<name>/main.rs pass", () => {
  const output = forkOutput(["alltypes_test"]);
  assert.deepEqual(parseTestOutput(output), {
    failed: [
      { name: "alltypes_test", target: "basic" },
      { name: "test_lzo", target: "integration" },
      { name: "later", target: "row_selection" },
    ],
    total: 340,
  });
  const verdict = judge({ status: 101, output, timedOut: false }, ["alltypes_test", "test_lzo", "row_selection"]);
  assert.deepEqual([verdict.pass, verdict.unexpected], [true, []]);
});

test("a failure in a tests/<name>/main.rs target is reported under that target", () => {
  const snapshot = "schema_snapshot::test_committed_file_schemas_are_unchanged";
  const output = forkOutput(["alltypes_test", snapshot]);
  assert.deepEqual(parseTestOutput(output).failed[1], { name: snapshot, target: "basic" });
  const verdict = judge({ status: 101, output, timedOut: false }, ["alltypes_test", "test_lzo", "row_selection"]);
  assert.deepEqual([verdict.pass, verdict.unexpected], [false, [snapshot]]);
  assert.equal(judge({ status: 101, output, timedOut: false }, ["basic", "integration", "row_selection"]).pass, true);
});

test("a target with a hyphen in its name fails once and is allowed under either spelling", () => {
  const output = [
    "     Running tests/my-test.rs (/t/target/debug/deps/my_test-0123456789abcdef)",
    "test a ... FAILED",
    "test result: FAILED. 0 passed; 1 failed; 0 ignored",
    "error: test failed, to rerun pass `--test my-test`",
  ].join("\n");
  assert.deepEqual(parseTestOutput(output).failed, [{ name: "a", target: "my_test" }]);
  for (const spelling of ["my-test", "my_test"]) assert.equal(judge({ status: 101, output, timedOut: false }, [spelling]).pass, true);
  assert.deepEqual(judge({ status: 101, output, timedOut: false }, ["my"]).unexpected, ["a"]);
  assert.equal(judge({ status: 101, output: "     Running tests/my-test.rs (x)\ntest a ... FAILED", timedOut: false }, ["my_test"]).pass, true);
});

test("a test binary under a folder with a space in its name names its target", () => {
  const output = ["     Running tests\\basic\\main.rs (C:\\Work\\My Project\\fork\\target\\debug\\deps\\basic-0123456789abcdef.exe)", "test alltypes_test ... FAILED"].join("\n");
  assert.deepEqual(parseTestOutput(output).failed, [{ name: "alltypes_test", target: "basic" }]);
});

test("judge accepts exit 0, expected failures by name segment or target, and refuses the rest", () => {
  const failing = (output, status = 101) => judge({ status, output, timedOut: false }, ["alltypes_test", "test_lzo"]);
  assert.equal(failing("", 0).pass, true);
  assert.equal(failing("test x::test_lzo ... FAILED").pass, true);
  assert.equal(failing("test x::test_lzo_more ... FAILED").pass, false);
  assert.equal(failing("test y ... FAILED\ntest x::test_lzo ... FAILED").unexpected.join(), "y");
  assert.equal(failing("     Running tests/alltypes_test.rs (x)\ntest anything ... FAILED").pass, true);
  assert.equal(failing("compile error").broken, true);
  assert.equal(judge({ status: 124, output: "", timedOut: true }, []).timedOut, true);
});

test("a failing doc-test beside an allowed failure fails the check under its own name", () => {
  const output = [
    "     Running tests/alltypes_test.rs (target/debug/deps/alltypes_test-0123456789abcdef)",
    "test alltypes_test ... FAILED",
    "test result: FAILED. 3 passed; 1 failed; 0 ignored",
    "error: test failed, to rerun pass `--test alltypes_test`",
    "   Doc-tests orc_rust",
    "test src/lib.rs - reader (line 3) ... FAILED",
    "test result: FAILED. 0 passed; 1 failed; 0 ignored",
    "error: doctest failed, to rerun pass `--doc`",
  ].join("\n");
  assert.deepEqual(parseTestOutput(output).failed, [
    { name: "alltypes_test", target: "alltypes_test" },
    { name: "src/lib.rs - reader (line 3)", target: "doc-tests orc_rust" },
  ]);
  const verdict = judge({ status: 101, output, timedOut: false }, ["alltypes_test", "test_lzo"]);
  assert.deepEqual([verdict.pass, verdict.unexpected], [false, ["src/lib.rs - reader (line 3)"]]);
});

test("a run whose test result lines count more failures than its test lines name fails and says how many", async () => {
  const expected = ["alltypes_test", "test_lzo"];
  const output = [
    "     Running tests/basic/main.rs (target/debug/deps/basic-bb31ba529d535471)",
    "test alltypes_test ... FAILED",
    "test result: FAILED. 131 passed; 3 failed; 3 ignored; 0 measured; 0 filtered out; finished in 2.90s",
    "error: test failed, to rerun pass `--test basic`",
  ].join("\n");
  const verdict = judge({ status: 101, output, timedOut: false }, expected);
  assert.deepEqual([verdict.pass, verdict.unexpected], [false, ["2 failures that no test line names"]]);
  assert.equal(judge({ status: 0, output, timedOut: false }, expected).pass, true);
  const unnamed = ["     Running tests/integration/main.rs (target/debug/deps/integration-64d190b6e6a9a180)", "test result: FAILED. 29 passed; 1 failed; 4 ignored", "error: test failed, to rerun pass `--test integration`"].join("\n");
  assert.deepEqual(judge({ status: 101, output: unnamed, timedOut: false }, ["integration"]).unexpected, ["1 failure that no test line names"]);
  const lines = [];
  const runner = async (command) => (command === "sh" ? { status: 101, output, timedOut: false } : { status: 0, output: `${"a".repeat(40)}\n` });
  const result = await forkMergeCheck({ fork: "/x", base: "b", prs: [7], remote: "origin", testCmd: "t", expected, timeoutMs: 1 }, runner, (line) => lines.push(line));
  assert.equal(result.exitCode, 1);
  assert.ok(lines.includes("TESTS failed: 2 failures that no test line names"), lines.join("\n"));
});

test("the failed counts of every test result line are summed, also when a later section has none", () => {
  const output = ["     Running tests/basic/main.rs (target/debug/deps/basic-bb31ba529d535471)", "test alltypes_test ... FAILED", "test result: FAILED. 131 passed; 3 failed; 3 ignored", "error: test failed, to rerun pass `--test basic`", "   Doc-tests orc_rust", "test result: ok. 2 passed; 0 failed; 0 ignored"].join("\n");
  assert.equal(parseTestOutput(output).total, 136);
  const verdict = judge({ status: 101, output, timedOut: false }, ["alltypes_test", "test_lzo"]);
  assert.deepEqual([verdict.pass, verdict.unexpected], [false, ["2 failures that no test line names"]]);
});

test("a test binary that crashes after an allowed failure fails the check under its target, and its named failure hides no unnamed one", () => {
  const crash = ["     Running tests/integration/main.rs (target/debug/deps/integration-64d190b6e6a9a180)", "test test_lzo ... FAILED", "error: test failed, to rerun pass `--test integration`"];
  const verdict = judge({ status: 101, output: crash.join("\n"), timedOut: false }, ["alltypes_test", "test_lzo"]);
  assert.deepEqual([verdict.pass, verdict.unexpected], [false, ["integration"]]);
  const hidden = [...crash, "     Running tests/basic/main.rs (target/debug/deps/basic-bb31ba529d535471)", "test alltypes_test ... FAILED", "test result: FAILED. 131 passed; 2 failed; 3 ignored", "error: test failed, to rerun pass `--test basic`"];
  assert.deepEqual(judge({ status: 101, output: hidden.join("\n"), timedOut: false }, ["alltypes_test", "test_lzo", "integration"]).unexpected, ["1 failure that no test line names"]);
});

test("a run killed at the timeout fails even when its output names only allowed failures", () => {
  const output = ["     Running tests/integration/main.rs (target/debug/deps/integration-64d190b6e6a9a180)", "test test_lzo ... FAILED"].join("\n");
  const verdict = judge({ status: 1, output, timedOut: true }, ["alltypes_test", "test_lzo"]);
  assert.deepEqual([verdict.pass, verdict.timedOut], [false, true]);
});

test("a doctest rerun line adds a failure of the doc-tests when no failing doc-test of them is named", () => {
  const failed = (...lines) => parseTestOutput(lines.join("\n")).failed;
  const docTest = "test src/lib.rs - reader (line 3) ... FAILED";
  const docResult = "test result: FAILED. 0 passed; 1 failed; 0 ignored";
  assert.deepEqual(failed("   Doc-tests orc_rust", "error: doctest failed, to rerun pass `--doc`"), [{ name: "doc-tests orc_rust", target: "doc-tests orc_rust" }]);
  assert.deepEqual(failed("   Doc-tests orc_rust", "error: doctest failed, to rerun pass `-p orc-rust --doc`"), [{ name: "doc-tests orc-rust", target: "doc-tests orc-rust" }]);
  assert.deepEqual(failed("   Doc-tests orc_rust", docTest, docResult, "error: doctest failed, to rerun pass `-p orc-rust --doc`"), [{ name: "src/lib.rs - reader (line 3)", target: "doc-tests orc_rust" }]);
  assert.deepEqual(failed("   Doc-tests orc_rust", docTest, docResult, "error: doctest failed, to rerun pass `-p orc-rust --doc`", "   Doc-tests orc_format", "error: doctest failed, to rerun pass `-p orc-format --doc`"), [
    { name: "src/lib.rs - reader (line 3)", target: "doc-tests orc_rust" },
    { name: "doc-tests orc-format", target: "doc-tests orc-format" },
  ]);
  const output = ["     Running tests/basic/main.rs (target/debug/deps/basic-bb31ba529d535471)", "test alltypes_test ... FAILED", "test result: FAILED. 133 passed; 1 failed; 3 ignored", "error: test failed, to rerun pass `--test basic`", "   Doc-tests orc_rust", "error: doctest failed, to rerun pass `--doc`"].join("\n");
  const verdict = judge({ status: 101, output, timedOut: false }, ["alltypes_test", "test_lzo"]);
  assert.deepEqual([verdict.pass, verdict.unexpected], [false, ["doc-tests orc_rust"]]);
});

test("a binary crate's unit-test failure is reported under the binary's name, and only the library's unit tests keep lib", () => {
  const output = [
    "     Running unittests src/lib.rs (target/debug/deps/orc_rust-0123456789abcdef)",
    "test reader::bad ... FAILED",
    "     Running unittests src/main.rs (target/debug/deps/orc_cli-0123456789abcdef)",
    "test args::parse ... FAILED",
    "test result: FAILED. 0 passed; 1 failed; 0 ignored",
    "error: test failed, to rerun pass `--bin orc-cli`",
    "     Running unittests src\\main.rs (target\\debug\\deps\\orc_tool-0123456789abcdef.exe)",
    "test run ... FAILED",
    "     Running unittests src/bin/zlib.rs (target/debug/deps/unzip-0123456789abcdef)",
    "test inflate ... FAILED",
    "     Running tests/suite/lib.rs (target/debug/deps/suite-0123456789abcdef)",
    "test case ... FAILED",
  ].join("\n");
  assert.deepEqual(parseTestOutput(output).failed, [
    { name: "reader::bad", target: "lib" },
    { name: "args::parse", target: "orc_cli" },
    { name: "run", target: "orc_tool" },
    { name: "inflate", target: "unzip" },
    { name: "case", target: "suite" },
  ]);
});

test("a failing should_panic test is named without its mode, so an allowed name still matches it", () => {
  const output = [
    "     Running unittests src/lib.rs (target/debug/deps/orc_rust-0123456789abcdef)",
    "test tests::test_lzo - should panic ... FAILED",
    "test result: FAILED. 0 passed; 1 failed; 0 ignored",
    "error: test failed, to rerun pass `--lib`",
    "   Doc-tests orc_rust",
    "test src/lib.rs - reader (line 3) ... FAILED",
    "test result: FAILED. 0 passed; 1 failed; 0 ignored",
    "error: doctest failed, to rerun pass `--doc`",
  ].join("\n");
  assert.deepEqual(parseTestOutput(output).failed, [
    { name: "tests::test_lzo", target: "lib" },
    { name: "src/lib.rs - reader (line 3)", target: "doc-tests orc_rust" },
  ]);
  const verdict = judge({ status: 101, output, timedOut: false }, ["alltypes_test", "test_lzo"]);
  assert.deepEqual([verdict.pass, verdict.unexpected], [false, ["src/lib.rs - reader (line 3)"]]);
});

test("a test binary that crashed without a test line adds a failure under its target from cargo's rerun line", () => {
  const failed = (...lines) => parseTestOutput(lines.join("\n")).failed;
  const lib = "     Running unittests src/lib.rs (target/debug/deps/orc_rust-0123456789abcdef)";
  const bin = "     Running unittests src/main.rs (target/debug/deps/orc_cli-0123456789abcdef)";
  const crashed = [{ name: "lib", target: "lib" }, { name: "orc-cli", target: "orc-cli" }];
  assert.deepEqual(failed(lib, "running 2 tests", "error: test failed, to rerun pass `--lib`", bin, "running 1 test", "error: test failed, to rerun pass `--bin orc-cli`"), crashed);
  assert.deepEqual(failed(lib, "running 2 tests", "error: test failed, to rerun pass `-p orc-rust --lib`", bin, "running 1 test", "error: test failed, to rerun pass `-p orc-rust --bin orc-cli`"), crashed);
  const result = "test result: FAILED. 0 passed; 1 failed; 0 ignored";
  assert.deepEqual(failed(lib, "test reader::bad ... FAILED", result, "error: test failed, to rerun pass `--lib`", bin, "test args::parse ... FAILED", result, "error: test failed, to rerun pass `--bin orc-cli`"), [
    { name: "reader::bad", target: "lib" },
    { name: "args::parse", target: "orc_cli" },
  ]);
  assert.deepEqual(failed("     Running benches/arrow_reader.rs (target/debug/deps/arrow_reader-0123456789abcdef)", "error: test failed, to rerun pass `--bench arrow_reader`", "     Running unittests examples/read.rs (target/debug/examples/read-0123456789abcdef)", "error: test failed, to rerun pass `--example read`"), [
    { name: "arrow_reader", target: "arrow_reader" },
    { name: "read", target: "read" },
  ]);
  const output = [
    "     Running unittests src/lib.rs (target/debug/deps/orc_rust-b58d42211784eb18)",
    "running 176 tests",
    "error: test failed, to rerun pass `--lib`",
    "     Running tests/integration/main.rs (target/debug/deps/integration-64d190b6e6a9a180)",
    "test test_lzo ... FAILED",
    "test result: FAILED. 29 passed; 1 failed; 4 ignored",
    "error: test failed, to rerun pass `--test integration`",
  ].join("\n");
  const verdict = judge({ status: 101, output, timedOut: false }, ["alltypes_test", "test_lzo"]);
  assert.deepEqual([verdict.pass, verdict.unexpected], [false, ["lib"]]);
});

test("a test binary that crashes after its test result line fails the check under its target, also beside an allowed failure", () => {
  const crashed = (cause) => [
    "     Running tests/basic/main.rs (target/debug/deps/basic-bb31ba529d535471)",
    "test alltypes_test ... FAILED",
    "test result: FAILED. 133 passed; 1 failed; 3 ignored",
    "error: test failed, to rerun pass `--test basic`",
    "",
    "Caused by:",
    `  process didn't exit successfully: \`target/debug/deps/basic-bb31ba529d535471\` (${cause})`,
  ].join("\n");
  for (const cause of ["signal: 11, SIGSEGV: invalid memory reference", "exit code: 0xc0000005, STATUS_ACCESS_VIOLATION"]) {
    const verdict = judge({ status: 101, output: crashed(cause), timedOut: false }, ["alltypes_test", "test_lzo"]);
    assert.deepEqual([verdict.pass, verdict.unexpected], [false, ["basic"]]);
  }
  const doc = ["   Doc-tests orc_rust", "test src/lib.rs - reader (line 3) ... FAILED", "test result: FAILED. 0 passed; 1 failed; 0 ignored", "error: doctest failed, to rerun pass `--doc`", "", "Caused by:", "  process didn't exit successfully: `rustdoc --test src/lib.rs` (signal: 6, SIGABRT: process abort signal)"];
  assert.deepEqual(parseTestOutput(doc.join("\n")).failed, [
    { name: "src/lib.rs - reader (line 3)", target: "doc-tests orc_rust" },
    { name: "doc-tests orc_rust", target: "doc-tests orc_rust" },
  ]);
});

test("the allowed failures alone pass, also beside a passing doc-test section", () => {
  const units = [
    "     Running unittests src/lib.rs (target/debug/deps/orc_rust-b58d42211784eb18)",
    "test result: ok. 176 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.55s",
    "     Running tests/basic/main.rs (target/debug/deps/basic-bb31ba529d535471)",
    "test alltypes_test ... FAILED",
    "test result: FAILED. 133 passed; 1 failed; 3 ignored; 0 measured; 0 filtered out; finished in 2.90s",
    "error: test failed, to rerun pass `--test basic`",
    "     Running tests/integration/main.rs (target/debug/deps/integration-64d190b6e6a9a180)",
    "test test_lzo ... FAILED",
    "test result: FAILED. 29 passed; 1 failed; 4 ignored; 0 measured; 0 filtered out; finished in 3.37s",
    "error: test failed, to rerun pass `--test integration`",
  ];
  const docTests = [
    "   Doc-tests orc_rust",
    "test src/lib.rs - (line 12) ... ok",
    "test src/lib.rs - reader (line 3) ... ok",
    "test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.80s",
  ];
  const summary = ["error: 2 targets failed:", "    `--test basic`", "    `--test integration`"];
  for (const lines of [[...units, ...summary], [...units, ...docTests, ...summary]]) {
    const verdict = judge({ status: 101, output: lines.join("\n"), timedOut: false }, ["alltypes_test", "test_lzo"]);
    assert.deepEqual([verdict.pass, verdict.unexpected], [true, []]);
  }
});

test("the git and test commands go through the injected runner", async () => {
  const calls = [];
  const runner = async (command, args) => {
    calls.push([command, ...args].join(" "));
    if (args.includes("--verify")) return { status: 0, output: "a".repeat(40) + "\n" };
    return { status: 1, output: "boom" };
  };
  await assert.rejects(forkMergeCheck({ fork: "/x", base: "b", prs: [1], remote: "origin", testCmd: "t", expected: [], timeoutMs: 1 }, runner, () => {}), /git /);
  assert.ok(calls.every((call) => call.startsWith("git ")));
});

test("the PR list comes from git ls-remote on the injected runner when none is given", async () => {
  const calls = [];
  const sha = "a".repeat(40);
  const runner = async (command, args) => {
    calls.push([command, ...args].join(" "));
    if (args.includes("--verify") && !args.some((arg) => arg.startsWith("refs/pull/"))) return { status: 0, output: sha + "\n" };
    if (args.includes("ls-remote")) return { status: 0, output: `${sha}\trefs/pull/9/head\n${sha}\trefs/pull/4/head\n` };
    return { status: 1, output: "stop" };
  };
  await assert.rejects(forkMergeCheck({ fork: "/x", base: "b", remote: "up", testCmd: "t", expected: [], timeoutMs: 1 }, runner, () => {}), /git /);
  assert.ok(calls.some((call) => call.endsWith("ls-remote --refs up refs/pull/*/head")));
  assert.ok(calls.some((call) => call.includes("refs/pull/4/head:")));
  assert.ok(calls.every((call) => call.startsWith("git ")));
});

test("on Windows the timeout signals nothing by process id when the program of a step has already ended", async (t) => {
  const signalled = [];
  t.mock.method(process, "kill", (...args) => signalled.push(args));
  const helper = "setTimeout(() => {}, 8000)";
  const program = `require("node:child_process").spawn(process.execPath, ["-e", ${JSON.stringify(helper)}], { stdio: "inherit", detached: true }).unref()`;
  const result = await run(process.execPath, ["-e", program], { cwd: root, timeoutMs: 5000, platform: "win32" });
  assert.deepEqual([result.status, result.timedOut, signalled], [0, true, []]);
});

test("on Windows the timeout ends a program that still runs", async () => {
  const started = Date.now();
  const result = await run(process.execPath, ["-e", "setTimeout(() => {}, 30000)"], { cwd: root, timeoutMs: 500, platform: "win32" });
  assert.deepEqual([result.status, result.timedOut], [1, true]);
  assert.ok(Date.now() - started < 20000);
});
