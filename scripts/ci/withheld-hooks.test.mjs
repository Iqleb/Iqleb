import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const ROOT = path.resolve(import.meta.dirname, "../..");
const CLEAN = "Tighten the reader guard (details withheld, see SECURITY.md)";
const LIMIT = "Cap the read at 64 MiB (details withheld, see SECURITY.md)";
const TIMING = "Fix the slow path, took 250 ms";
const ATTRIBUTION = "Fix the guard\n\nCo-Authored-By: Claude <noreply@anthropic.com>";

function sh(cwd, args, { env = {}, input, program = "git" } = {}) {
  const clean = { ...process.env, ...env };
  for (const key of ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_PREFIX", "GIT_COMMON_DIR"]) delete clean[key];
  return spawnSync(program, args, { cwd, encoding: "utf8", env: clean, input, stdio: ["pipe", "pipe", "pipe"] });
}

function git(cwd, ...args) {
  const result = sh(cwd, args);
  assert.equal(result.status, 0, `git ${args.join(" ")}: ${result.stderr}`);
  return (result.stdout + result.stderr).trim();
}

function write(root, file, text) {
  fs.mkdirSync(path.dirname(path.join(root, file)), { recursive: true });
  fs.writeFileSync(path.join(root, file), text);
}

function repo(t, { script = true } = {}) {
  const root = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "whh-")));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  git(root, "init", "-q", "-b", "main");
  git(root, "config", "user.name", "t");
  git(root, "config", "user.email", "t@example.com");
  fs.mkdirSync(path.join(root, ".githooks"));
  for (const hook of ["commit-msg", "pre-commit", "pre-merge-commit"]) {
    fs.copyFileSync(path.join(ROOT, ".githooks", hook), path.join(root, ".githooks", hook));
    fs.chmodSync(path.join(root, ".githooks", hook), 0o755);
  }
  for (const stub of ["staged-guard", "conflict-markers", "comment-only"]) write(root, `scripts/ci/${stub}.mjs`, "process.exit(0);\n");
  if (script) fs.copyFileSync(path.join(ROOT, "scripts/ci/withheld-check.mjs"), path.join(root, "scripts/ci/withheld-check.mjs"));
  git(root, "config", "core.hooksPath", ".githooks");
  git(root, "add", "-A");
  assert.equal(sh(root, ["commit", "-q", "--no-verify", "-m", "base"]).status, 0);
  return root;
}

function mark(root) {
  assert.equal(sh(root, [path.join(ROOT, "scripts/ci/withheld-check.mjs"), "--mark"], { program: "node" }).status, 0);
}

function commit(root, message, ...extra) {
  const file = `f-${Math.random()}.txt`;
  write(root, file, "x\n");
  git(root, "add", file);
  return sh(root, ["commit", "-q", ...extra, "-m", message]);
}

test("no marker and no flag: any message commits unchanged", (t) => {
  const root = repo(t);
  for (const message of [LIMIT.replace(" (details withheld, see SECURITY.md)", ""), TIMING, CLEAN]) {
    assert.equal(commit(root, message).status, 0, message);
  }
});

test("a message with the marker words is checked without the flag", (t) => {
  const root = repo(t);
  const refused = commit(root, LIMIT);
  assert.equal(refused.status, 1);
  assert.match((refused.stdout + refused.stderr), /COMMIT-MSG GATE FAILED — the message breaks the withheld-issue policy/);
  assert.match((refused.stdout + refused.stderr), /^line 1: Cap the read at 64 MiB/m);
  assert.equal(commit(root, CLEAN).status, 0);
});

test("flag and a clean message commits; flag and a limit value or a timing is refused with the offending line", (t) => {
  const root = repo(t);
  mark(root);
  assert.equal(commit(root, "Tighten the reader guard").status, 0);
  const limit = commit(root, "Cap the read at 64 MiB");
  assert.equal(limit.status, 1);
  assert.match((limit.stdout + limit.stderr), /^line 1: Cap the read at 64 MiB$/m);
  const timing = commit(root, `Subject\n\nBody line\n${TIMING}`);
  assert.equal(timing.status, 1);
  assert.match((timing.stdout + timing.stderr), /^line 4: Fix the slow path, took 250 ms$/m);
  assert.equal(git(root, "log", "--format=%s", "-1"), "Tighten the reader guard");
});

test("a subject that starts with an issue number is read, not dropped as a comment", (t) => {
  const root = repo(t);
  mark(root);
  const refused = commit(root, "#3615 Lower the sample bound to 8 GiB so both bounds hold a few seconds, measured");
  assert.equal(refused.status, 1);
  assert.match(refused.stdout + refused.stderr, /^line 1: #3615 Lower the sample bound to 8 GiB/m);
  assert.equal(commit(root, "#3615 Keep limit values and timings out of the public docs and test names").status, 0);
  const marked = commit(root, "#3615 Cap the read at 64 MiB (details withheld, see SECURITY.md)");
  assert.equal(marked.status, 1);
});

test("marker words on a subject that starts with an issue number are checked without the flag", (t) => {
  const root = repo(t);
  assert.equal(commit(root, "#3615 Cap the read at 64 MiB (details withheld, see SECURITY.md)").status, 1);
  assert.equal(commit(root, "#3615 Cap the read at 64 MiB").status, 0);
});

test("text below the scissors line of a verbose commit is not read", (t) => {
  const root = repo(t);
  mark(root);
  write(root, "f.txt", "1\n");
  git(root, "add", "f.txt");
  const file = path.join(root, "..", `${path.basename(root)}-msg.txt`);
  t.after(() => fs.rmSync(file, { force: true }));
  fs.writeFileSync(file, "Tighten the guard\n# ------------------------ >8 ------------------------\n+took 250 ms\n");
  assert.equal(sh(root, ["commit", "-q", "--cleanup=scissors", "-F", file]).status, 0);
});

test("the flag lives in the git dir of the worktree and leaves the tree clean", (t) => {
  const root = repo(t);
  mark(root);
  assert.equal(git(root, "status", "--porcelain"), "");
  assert.ok(fs.existsSync(path.join(root, ".git", "iqleb-withheld")));
});

test("the flag belongs to one worktree", (t) => {
  const root = repo(t);
  const other = `${root}-other`;
  t.after(() => fs.rmSync(other, { recursive: true, force: true }));
  git(root, "worktree", "add", "-q", "-b", "other", other);
  mark(other);
  assert.equal(git(other, "rev-parse", "--git-path", "iqleb-withheld").includes("worktrees"), true);
  assert.equal(commit(root, "Cap the read at 64 MiB").status, 0);
  assert.equal(commit(other, "Cap the read at 64 MiB").status, 1);
});

test("the attribution check still refuses with and without the flag", (t) => {
  const root = repo(t);
  for (const flagged of [false, true]) {
    if (flagged) mark(root);
    const result = commit(root, ATTRIBUTION);
    assert.equal(result.status, 1);
    assert.match((result.stdout + result.stderr), /COMMIT-MSG GATE FAILED — the message carries tool attribution/);
  }
});

test("amend, revert and merge follow the same rule and --no-verify skips it", (t) => {
  const root = repo(t);
  assert.equal(commit(root, "Ordinary change 12 MiB").status, 0);
  mark(root);
  assert.equal(sh(root, ["commit", "-q", "--amend", "-m", "Cap the read at 64 MiB"]).status, 1);
  assert.equal(sh(root, ["commit", "-q", "--amend", "-m", "Tighten the reader guard"]).status, 0);
  assert.equal(sh(root, ["revert", "--no-edit", "HEAD"]).status, 0);
  git(root, "checkout", "-q", "-b", "side");
  assert.equal(commit(root, "Side change").status, 0);
  git(root, "checkout", "-q", "main");
  assert.equal(commit(root, "Main change").status, 0);
  assert.equal(sh(root, ["merge", "--no-ff", "-q", "-m", "Merge branch side", "side"]).status, 0);
  assert.equal(commit(root, "Cap the read at 64 MiB", "--no-verify").status, 0);
});

test("a rebase that rewords runs the same rule", (t) => {
  const root = repo(t);
  assert.equal(commit(root, "First").status, 0);
  mark(root);
  const editor = path.join(root, "..", `${path.basename(root)}-editor.mjs`);
  t.after(() => fs.rmSync(editor, { force: true }));
  fs.writeFileSync(editor, `import fs from "node:fs";\nfs.writeFileSync(process.argv[2], process.env.NEW_MESSAGE + "\\n");\n`);
  const reword = (message) =>
    sh(root, ["rebase", "-i", "HEAD~1"], {
      env: { GIT_SEQUENCE_EDITOR: `node -e "const f=process.argv[1];const fs=require('fs');fs.writeFileSync(f,fs.readFileSync(f,'utf8').replace(/^pick/m,'reword'))"`, GIT_EDITOR: `node "${editor.replaceAll("\\", "/")}"`, NEW_MESSAGE: message },
    });
  const refused = reword("Cap the read at 64 MiB");
  assert.notEqual(refused.status, 0);
  assert.match(refused.stdout + refused.stderr, /COMMIT-MSG GATE FAILED/);
  git(root, "rebase", "--abort");
  assert.equal(reword("Tighten the reader guard").status, 0, "clean reword");
});

test("Windows line endings are read like Unix ones", (t) => {
  const root = repo(t);
  mark(root);
  const file = path.join(root, "..", `${path.basename(root)}-msg.txt`);
  t.after(() => fs.rmSync(file, { force: true }));
  write(root, "f.txt", "1\n");
  git(root, "add", "f.txt");
  fs.writeFileSync(file, "Tighten the guard\r\n\r\nBody\r\n");
  assert.equal(sh(root, ["commit", "-q", "-F", file]).status, 0);
  write(root, "f.txt", "2\n");
  git(root, "add", "f.txt");
  fs.writeFileSync(file, "Tighten the guard\r\n\r\nTook 250 ms\r\n");
  const refused = sh(root, ["commit", "-q", "-F", file]);
  assert.equal(refused.status, 1);
  assert.match((refused.stdout + refused.stderr), /^line 3: Took 250 ms\r?$/m);
});

test("comment lines of the message template are not read", (t) => {
  const root = repo(t);
  mark(root);
  write(root, "f.txt", "1\n");
  git(root, "add", "f.txt");
  const file = path.join(root, "..", `${path.basename(root)}-msg.txt`);
  t.after(() => fs.rmSync(file, { force: true }));
  fs.writeFileSync(file, "Tighten the guard\n# Changes to be committed: 64 MiB\n");
  assert.equal(sh(root, ["commit", "-q", "--cleanup=strip", "-F", file]).status, 0);
});

test("the hook fails open when the script is missing or crashes", (t) => {
  const missing = repo(t, { script: false });
  mark(missing);
  assert.equal(commit(missing, "Cap the read at 64 MiB").status, 0);
  const broken = repo(t);
  write(broken, "scripts/ci/withheld-check.mjs", `throw new Error("boom");\n`);
  write(broken, ".git/iqleb-withheld", "withheld\n");
  assert.equal(commit(broken, "Cap the read at 64 MiB").status, 0);
  write(broken, "scripts/ci/withheld-check.mjs", `process.exit(2);\n`);
  assert.equal(commit(broken, "Cap the read at 64 MiB").status, 0);
});

test("the hook fails open when node is not on the path", { skip: process.platform === "win32" }, (t) => {
  const root = repo(t);
  mark(root);
  const bin = path.join(root, "..", `${path.basename(root)}-bin`);
  t.after(() => fs.rmSync(bin, { recursive: true, force: true }));
  fs.mkdirSync(bin);
  const only = path.join(bin, "hooks");
  fs.mkdirSync(only);
  fs.copyFileSync(path.join(root, ".githooks/commit-msg"), path.join(only, "commit-msg"));
  fs.chmodSync(path.join(only, "commit-msg"), 0o755);
  git(root, "config", "core.hooksPath", only);
  for (const tool of ["git", "bash", "sed", "grep", "env", "dirname"]) {
    const found = spawnSync("sh", ["-c", `command -v ${tool}`], { encoding: "utf8" }).stdout.trim();
    if (found) fs.symlinkSync(found, path.join(bin, tool));
  }
  write(root, "f.txt", "x\n");
  git(root, "add", "f.txt");
  const result = sh(root, ["commit", "-q", "-m", "Cap the read at 64 MiB"], { env: { PATH: bin } });
  assert.equal(result.status, 0, result.stdout + result.stderr);
});

function stage(root, file, text) {
  write(root, file, text);
  git(root, "add", file);
}

test("pre-commit with the flag refuses added test and fixture names with figures and deny words", (t) => {
  const root = repo(t);
  mark(root);
  write(root, ".git/iqleb-withheld-deny", "# private\nlattice\n\n");
  stage(root, "core/tests/a.rs", "fn caps_at_64_mib() {}\n");
  const refused = sh(root, ["commit", "-q", "-m", "Add a test"]);
  assert.equal(refused.status, 1);
  assert.match((refused.stdout + refused.stderr), /^name core\/tests\/a\.rs:1: caps_at_64_mib \(size, time or ratio unit\)$/m);
  assert.match((refused.stdout + refused.stderr), /PRE-COMMIT GATE FAILED/);
  git(root, "reset", "-q");
  stage(root, "core/tests/a.rs", "fn lattice_walk() {}\n");
  const denied = sh(root, ["commit", "-q", "-m", "Add a test"]);
  assert.match(denied.stdout + denied.stderr, /lattice_walk \(deny list word\)/);
  git(root, "reset", "-q");
  stage(root, "core/tests/a.rs", "fn seeded_family_reads_cleanly() {}\n");
  assert.equal(sh(root, ["commit", "-q", "-m", "Add a test"]).status, 0);
});

test("pre-commit without the flag never runs the names check", (t) => {
  const root = repo(t);
  stage(root, "core/tests/a.rs", "fn caps_at_64_mib() {}\n");
  assert.equal(sh(root, ["commit", "-q", "-m", "Add a test"]).status, 0);
});

test("pre-commit checks only added lines and added paths of the staged diff", (t) => {
  const root = repo(t);
  stage(root, "core/tests/a.rs", "fn old_64_mib_case() {}\n");
  stage(root, "core/tests/fixtures_64_mib.bin", "x\n");
  assert.equal(sh(root, ["commit", "-q", "--no-verify", "-m", "old"]).status, 0);
  mark(root);
  stage(root, "core/tests/a.rs", "fn old_64_mib_case() {}\nfn fine_case() {}\n");
  assert.equal(sh(root, ["commit", "-q", "-m", "edit"]).status, 0);
  fs.rmSync(path.join(root, "core/tests/fixtures_64_mib.bin"));
  git(root, "add", "-A");
  assert.equal(sh(root, ["commit", "-q", "-m", "delete"]).status, 0);
  fs.writeFileSync(path.join(root, "core/tests/a.rs"), "fn fine_case() {}\n");
  git(root, "add", "-A");
  assert.equal(sh(root, ["commit", "-q", "-m", "remove the old line"]).status, 0);
});

test("pre-commit refuses an added fixture path and an unstaged name does not count", (t) => {
  const root = repo(t);
  mark(root);
  write(root, "core/tests/b.rs", "fn caps_at_64_mib() {}\n");
  stage(root, "tools/mockdata/case_4096_bytes.bin", "x\n");
  const refused = sh(root, ["commit", "-q", "-m", "Add fixture"]);
  assert.equal(refused.status, 1);
  assert.match((refused.stdout + refused.stderr), /^name tools\/mockdata\/case_4096_bytes\.bin:0: /m);
  assert.doesNotMatch((refused.stdout + refused.stderr), /b\.rs/);
});

test("pre-commit with the flag sees a partial commit through its temporary index", (t) => {
  const root = repo(t);
  mark(root);
  stage(root, "core/tests/a.rs", "fn caps_at_64_mib() {}\n");
  const refused = sh(root, ["commit", "-q", "-m", "Add", "core/tests/a.rs"]);
  assert.equal(refused.status, 1);
  assert.match((refused.stdout + refused.stderr), /caps_at_64_mib/);
});

test("pre-commit fails open when the script is missing or crashes", (t) => {
  const root = repo(t, { script: false });
  mark(root);
  stage(root, "core/tests/a.rs", "fn caps_at_64_mib() {}\n");
  assert.equal(sh(root, ["commit", "-q", "-m", "Add"]).status, 0);
  write(root, "scripts/ci/withheld-check.mjs", `throw new Error("boom");\n`);
  stage(root, "core/tests/c.rs", "fn caps_at_64_mib() {}\n");
  assert.equal(sh(root, ["commit", "-q", "-m", "Add"]).status, 0);
});

const NOISE = [
  "deadline exceeded",
  "timeline: the run took too long",
  "(node:1) Warning: line 5 of the module is slow",
  "Error: bad pathname",
  "TypeError: filename is not defined\n    at name (file:///x.mjs:1:1)",
];

test("a crash that exits 1 with text containing line or name is not a withheld hit", (t) => {
  for (const noise of NOISE) {
    const root = repo(t);
    mark(root);
    write(root, "scripts/ci/withheld-check.mjs", `process.stderr.write(${JSON.stringify(`${noise}\n`)});process.exit(1);\n`);
    assert.equal(commit(root, "Cap the read at 64 MiB").status, 0, `commit-msg: ${noise}`);
    stage(root, "core/tests/a.rs", "fn caps_at_64_mib() {}\n");
    assert.equal(sh(root, ["commit", "-q", "-m", "Add"]).status, 0, `pre-commit: ${noise}`);
  }
});

test("the marker words are matched in any letter case without the flag", (t) => {
  const root = repo(t);
  for (const marker of ["Details Withheld, see SECURITY.md", "DETAILS WITHHELD"]) {
    const refused = commit(root, `Cap the read at 64 MiB (${marker})`);
    assert.equal(refused.status, 1, marker);
    assert.match(refused.stdout + refused.stderr, /^line 1: Cap the read at 64 MiB/m);
  }
});
