import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { lockedOffenders, lockedPaths } from "./locked-tests.mjs";

const SCRIPT = path.resolve(import.meta.dirname, "staged-guard.mjs");
const TEST_FILE = "scripts/thing.test.mjs";

function git(cwd, ...args) {
  return execFileSync("git", args, { cwd, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
}

function write(cwd, file, content) {
  const full = path.join(cwd, file);
  mkdirSync(path.dirname(full), { recursive: true });
  writeFileSync(full, content);
}

function commit(cwd, file, content, message) {
  write(cwd, file, content);
  git(cwd, "add", "--", file);
  git(cwd, "commit", "-q", "-m", message);
}

function branchWithLockedTest(t) {
  const cwd = mkdtempSync(path.join(os.tmpdir(), "locked-tests-"));
  t.after(() => rmSync(cwd, { recursive: true, force: true }));
  git(cwd, "init", "-q", "-b", "main");
  git(cwd, "config", "user.email", "t@example.com");
  git(cwd, "config", "user.name", "t");
  git(cwd, "config", "commit.gpgsign", "false");
  commit(cwd, "README.md", "hello\n", "init");
  git(cwd, "update-ref", "refs/remotes/origin/main", "HEAD");
  git(cwd, "switch", "-q", "-c", "feature/issue-1-x");
  commit(cwd, TEST_FILE, "fails\n", `Failing tests for #1\n\nLocked-tests: ${TEST_FILE}, scripts/other.test.mjs`);
  return cwd;
}

function guard(cwd, args = [], env = {}) {
  const result = spawnSync("node", [SCRIPT, ...args], { cwd, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], env: { ...process.env, IQLEB_TEST_WRITER: "", ...env } });
  return { status: result.status, out: result.stdout + result.stderr };
}

test("a Locked-tests trailer names comma-separated paths, one or more lines", () => {
  assert.deepEqual(lockedPaths("Subject\n\nLocked-tests: a.test.mjs, b/c.rs\nlocked-tests: d.rs\n"), ["a.test.mjs", "b/c.rs", "d.rs"]);
  assert.deepEqual(lockedPaths("Subject\n\nmentions Locked-tests: in prose"), []);
  assert.deepEqual(lockedPaths("Subject\n\nLocked-tests:\nnext paragraph\n"), []);
});

test("the builder's staged change to a locked test is refused and other files pass", (t) => {
  const cwd = branchWithLockedTest(t);
  write(cwd, "scripts/thing.mjs", "impl\n");
  git(cwd, "add", "scripts/thing.mjs");
  assert.equal(guard(cwd).status, 0);
  write(cwd, TEST_FILE, "weakened\n");
  git(cwd, "add", TEST_FILE);
  const { status, out } = guard(cwd);
  assert.equal(status, 1);
  assert.match(out, /scripts\/thing\.test\.mjs: the test writer locked it in [0-9a-f]{12}/);
  assert.doesNotMatch(out, /scripts\/thing\.mjs:/);
});

test("a test-writer session may change its own locked tests", (t) => {
  const cwd = branchWithLockedTest(t);
  write(cwd, TEST_FILE, "fails better\n");
  git(cwd, "add", TEST_FILE);
  assert.equal(guard(cwd, [], { IQLEB_TEST_WRITER: "1" }).status, 0);
});

test("a branch with no trailer locks nothing", (t) => {
  const cwd = branchWithLockedTest(t);
  git(cwd, "reset", "-q", "--hard", "origin/main");
  commit(cwd, TEST_FILE, "plain\n", "no trailer");
  write(cwd, TEST_FILE, "edited\n");
  git(cwd, "add", TEST_FILE);
  assert.equal(guard(cwd).status, 0);
});

test("with --base a later builder commit to a locked test is refused, the writer's own is not", (t) => {
  const cwd = branchWithLockedTest(t);
  commit(cwd, TEST_FILE, "fails more\n", `More failing tests\n\nLocked-tests: ${TEST_FILE}`);
  commit(cwd, "scripts/thing.mjs", "impl\n", "Implement");
  assert.equal(guard(cwd, ["--base", "origin/main"]).status, 0);
  commit(cwd, TEST_FILE, "passes\n", "Loosen the test");
  const { status, out } = guard(cwd, ["--base", "origin/main"]);
  assert.equal(status, 1);
  assert.match(out, /scripts\/thing\.test\.mjs: changed in [0-9a-f]{12} after the test writer locked it in [0-9a-f]{12}/);
});

test("main's own change to a locked test does not count in a merge or with --base", (t) => {
  const cwd = branchWithLockedTest(t);
  git(cwd, "switch", "-q", "main");
  commit(cwd, TEST_FILE, "main's version\n", "main adds the file");
  git(cwd, "update-ref", "refs/remotes/origin/main", "HEAD");
  git(cwd, "switch", "-q", "feature/issue-1-x");
  spawnSync("git", ["merge", "-q", "--no-commit", "-X", "theirs", "main"], { cwd, stdio: "ignore" });
  assert.equal(guard(cwd).status, 0);
  git(cwd, "commit", "-q", "--no-edit");
  assert.equal(guard(cwd, ["--base", "origin/main"]).status, 0);
});

test("with --base a git log that fails is an error, not a pass", (t) => {
  const cwd = branchWithLockedTest(t);
  const { status, out } = guard(cwd, ["--base", "no-such-ref"]);
  assert.equal(status, 1);
  assert.match(out, /STAGED GUARD ERROR/);
});

test("lockedOffenders throws a failed git log with a base and locks nothing without one", () => {
  const failing = () => {
    throw new Error("bad revision");
  };
  assert.throws(() => lockedOffenders(failing, "no-such-ref", {}), /bad revision/);
  assert.deepEqual(lockedOffenders(failing, undefined, {}), []);
});

test("a Locked-tests line already on main locks nothing on the branch", (t) => {
  const cwd = branchWithLockedTest(t);
  git(cwd, "update-ref", "refs/remotes/origin/main", "HEAD");
  write(cwd, TEST_FILE, "edited on a later branch\n");
  git(cwd, "add", TEST_FILE);
  assert.equal(guard(cwd).status, 0);
});
