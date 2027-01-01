import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { pathToFileURL } from "node:url";

const ROOT = path.resolve(import.meta.dirname, "..", "..");
const env = { ...process.env, GIT_CONFIG_GLOBAL: "/dev/null", GIT_CONFIG_NOSYSTEM: "1" };
for (const name of ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_PREFIX", "GIT_COMMON_DIR", "IQLEB_STAGED_INDEX", "IQLEB_PRE_MERGE", "NODE_TEST_CONTEXT"]) delete env[name];

const STUB = `import fs from "node:fs";
import path from "node:path";
const name = path.basename(process.argv[1]);
fs.appendFileSync(process.env.LIGHT_CALLS, JSON.stringify([name, ...process.argv.slice(2), ...(name === "docs-lint.mjs" ? [fs.readFileSync(0, "utf8")] : [])]) + "\\n");
process.exit(name === process.env.LIGHT_FAIL ? 1 : name === "comment-only.mjs" ? 1 : 0);
`;

function repo(t) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "light-commit-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 }));
  const cwd = path.join(dir, "repo");
  fs.mkdirSync(cwd);
  const run = (command, args, extra = {}) => spawnSync(command, args, { cwd, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], env: { ...env, LIGHT_CALLS: path.join(dir, "calls"), ...extra } });
  const git = (...args) => {
    const result = run("git", args);
    assert.equal(result.status, 0, result.stderr);
  };
  const write = (file, text = "x\n") => {
    fs.mkdirSync(path.dirname(path.join(cwd, file)), { recursive: true });
    fs.writeFileSync(path.join(cwd, file), text);
  };
  git("init", "-q", "-b", "main");
  for (const [key, value] of [["user.email", "t@example.com"], ["user.name", "t"], ["core.autocrlf", "false"]]) git("config", key, value);
  for (const name of ["staged-guard", "conflict-markers", "test-hygiene", "docs-lint", "comment-only"]) write(`scripts/ci/${name}.mjs`, STUB);
  write("scripts/watch-command.mjs", STUB);
  for (const file of [".githooks/pre-commit", ".githooks/pre-merge-commit", "scripts/ci/light-commit.mjs"]) write(file, fs.readFileSync(path.join(ROOT, file), "utf8"));
  for (const file of ["docs/a.md", "scripts/a.mjs", "scripts/a.rs", "scripts/ci/classify-changes.mjs", "README.md", "THIRD-PARTY-NOTICES.md", "core/README.md", "core/src/a.txt", ".agents/a.md", "package.json"]) write(file, `${file}\nline two\nline three\n`);
  for (const hook of ["pre-commit", "pre-merge-commit"]) fs.chmodSync(path.join(cwd, ".githooks", hook), 0o755);
  git("add", "-A");
  git("commit", "-q", "-m", "base");
  git("config", "core.hooksPath", ".githooks");
  const gated = (args, extra) => {
    fs.rmSync(path.join(dir, "calls"), { force: true });
    const result = run("git", args, extra);
    const calls = fs.readFileSync(path.join(dir, "calls"), "utf8").trim().split("\n").map((line) => JSON.parse(line));
    return { code: result.status, output: result.stdout + result.stderr, calls, full: calls.some((call) => call.includes("--hold")) };
  };
  return { cwd, git, write, merge: (...args) => gated(["merge", "--no-ff", ...args]), commit: (args = [], extra) => gated(["commit", "-m", "change", ...args], extra) };
}

test("a commit of documents, scripts and top-level Markdown runs the Node checks on the staged files and leaves the build slot alone", (t) => {
  const { git, write, commit } = repo(t);
  for (const file of ["docs/a.md", "scripts/a.mjs", "README.md"]) write(file, "changed\n");
  git("add", "-A");
  const { code, output, calls, full } = commit();
  assert.equal(code, 0, output);
  assert.equal(full, false);
  assert.deepEqual(calls.filter(([name]) => name === "test-hygiene.mjs"), [["test-hygiene.mjs", "--staged"]]);
  assert.deepEqual(calls.filter(([name]) => name === "conflict-markers.mjs"), [["conflict-markers.mjs", "--staged"]]);
  assert.deepEqual(calls.filter(([name]) => name === "docs-lint.mjs"), [["docs-lint.mjs", "README.md\ndocs/a.md\nscripts/a.mjs"]]);
  assert.match(output, /PRE-COMMIT GATE PASSED/);
});

for (const failing of ["test-hygiene.mjs", "docs-lint.mjs"]) {
  test(`a failing ${failing} blocks the commit without the full gate`, (t) => {
    const { git, write, commit } = repo(t);
    write("docs/a.md", "changed\n");
    git("add", "-A");
    const { code, output, full } = commit([], { LIGHT_FAIL: failing });
    assert.equal(code, 1, output);
    assert.equal(full, false);
    assert.match(output, new RegExp(`FAIL  ${failing}[\\s\\S]*PRE-COMMIT GATE FAILED`));
  });
}

for (const file of ["scripts/a.rs", "scripts/ci/classify-changes.mjs", "THIRD-PARTY-NOTICES.md", "core/README.md", "core/src/a.txt", ".agents/a.md", "package.json", ".githooks/pre-commit"]) {
  test(`a staged ${file} beside a document takes the full gate`, (t) => {
    const { git, write, commit, cwd } = repo(t);
    write("docs/a.md", "changed\n");
    fs.appendFileSync(path.join(cwd, file), "\n");
    git("add", "-A");
    const { code, output, full } = commit();
    assert.equal(code, 0, output);
    assert.equal(full, true);
  });
}

test("a file renamed out of another folder, or deleted there, takes the full gate", (t) => {
  const { git, commit } = repo(t);
  git("mv", "core/src/a.txt", "docs/moved.txt");
  assert.equal(commit().full, true);
  git("rm", "-q", "core/README.md");
  assert.equal(commit().full, true);
});

test("a clean merge, a merge in progress and an empty stage take the full gate", (t) => {
  const { git, write, commit, merge } = repo(t);
  assert.equal(commit(["--allow-empty"]).full, true);
  git("switch", "-q", "-c", "other");
  write("docs/b.md");
  git("add", "-A");
  git("commit", "-q", "-m", "other", "--no-verify");
  git("switch", "-q", "main");
  write("docs/c.md");
  git("add", "-A");
  git("commit", "-q", "-m", "main", "--no-verify");
  assert.equal(merge("-m", "clean merge", "other").full, true);
  git("reset", "-q", "--hard", "HEAD~1");
  git("merge", "-q", "--no-ff", "--no-commit", "other");
  assert.equal(commit().full, true);
});

test("a staged document missing from the working tree is still linted", (t) => {
  const { cwd, git, write, commit } = repo(t);
  write("docs/new.md");
  git("add", "-A");
  fs.rmSync(path.join(cwd, "docs/new.md"));
  assert.deepEqual(commit().calls.filter(([name]) => name === "docs-lint.mjs"), [["docs-lint.mjs", "docs/new.md"]]);
});

test("a git diff that fails blocks the commit", (t) => {
  const { cwd, git, write, commit } = repo(t);
  write("docs/a.md", "changed\n");
  git("add", "-A");
  const fake = path.join(cwd, "..", "fail-diff.mjs");
  fs.writeFileSync(fake, `import child from "node:child_process";
import { syncBuiltinESMExports } from "node:module";
const real = child.spawnSync;
child.spawnSync = (command, args, options) => (args.includes("--diff-filter=d") ? { status: 128, stdout: "" } : real(command, args, options));
syncBuiltinESMExports();
`);
  const { code, output, full } = commit([], { NODE_OPTIONS: `--import=${pathToFileURL(fake)}` });
  assert.equal(code, 1, output);
  assert.equal(full, false);
});

test("an emptied light-commit script leaves every commit to the full gate", (t) => {
  const { git, write, commit } = repo(t);
  write("scripts/ci/light-commit.mjs", "");
  write("docs/a.md", "changed\n");
  git("add", "docs/a.md");
  assert.equal(commit().full, true);
});

test("a commit of named paths is judged by its own index, and a deleted document is not linted", (t) => {
  const { git, write, commit } = repo(t);
  write("core/src/a.txt", "staged for later\n");
  git("add", "-A");
  write("docs/a.md", "changed\n");
  assert.equal(commit(["docs/a.md"]).full, false);
  write("core/src/a.txt", "again\n");
  assert.equal(commit(["core/src/a.txt"]).full, true);
  git("rm", "-q", "docs/a.md");
  const { code, output, calls, full } = commit();
  assert.equal(code, 0, output);
  assert.equal(full, false);
  assert.deepEqual(calls.filter(([name]) => name === "docs-lint.mjs"), []);
});

for (const [name, own, full] of [["a document", "docs/own.md", false], ["a source file", "core/src/own.txt", true]]) {
  test(`merging main into a branch that changes ${name} is judged by the paths of the branch`, (t) => {
    const { git, write, commit, merge } = repo(t);
    git("switch", "-q", "-c", "topic");
    write(own);
    git("add", "-A");
    git("commit", "-q", "-m", "own", "--no-verify");
    git("switch", "-q", "main");
    write("core/src/a.txt", "main moved\n");
    git("commit", "-qam", "main", "--no-verify");
    git("update-ref", "refs/remotes/origin/main", "main");
    git("switch", "-q", "topic");
    const clean = merge("-m", "clean merge", "main");
    assert.equal(clean.code, 0, clean.output);
    assert.equal(clean.full, full);
    if (!full) assert.deepEqual(clean.calls.filter(([script]) => script === "docs-lint.mjs"), [["docs-lint.mjs", own]]);
    git("reset", "-q", "--hard", "HEAD~1");
    git("merge", "-q", "--no-ff", "--no-commit", "main");
    assert.equal(commit().full, full);
  });
}
