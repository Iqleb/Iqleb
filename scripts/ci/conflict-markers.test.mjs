import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const ROOT = path.resolve(import.meta.dirname, "../..");
const SCRIPT = path.join(ROOT, "scripts/ci/conflict-markers.mjs");
const ALLOWLIST = ".agents/policy/conflict-marker-allowlist.txt";
const MARKED = "before\n<<<<<<< HEAD\nours\n=======\ntheirs\n>>>>>>> main\nafter\n";
let dir;
let counter = 0;

function git(cwd, args, options = {}) {
  const result = spawnSync("git", ["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false", ...args], { cwd, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
  if (!options.allowFailure) assert.equal(result.status, 0, result.stderr);
  return result;
}

function write(repo, files) {
  for (const [file, text] of Object.entries(files)) {
    fs.mkdirSync(path.dirname(path.join(repo, file)), { recursive: true });
    fs.writeFileSync(path.join(repo, file), text);
  }
}

function commit(repo, files, message = "c") {
  write(repo, files);
  git(repo, ["add", "-A"]);
  git(repo, ["commit", "-q", "--no-verify", "-m", message]);
}

function newRepo(files = { "README.md": "readme\n" }) {
  const repo = path.join(dir, `repo${counter++}`);
  fs.mkdirSync(repo);
  git(repo, ["init", "-q", "-b", "main"]);
  commit(repo, files, "base");
  return repo;
}

function conflictedMerge(repo, files) {
  git(repo, ["checkout", "-q", "-b", "feature"]);
  commit(repo, Object.fromEntries(Object.keys(files).map((file) => [file, "feature side\n"])), "feature");
  git(repo, ["checkout", "-q", "main"]);
  commit(repo, Object.fromEntries(Object.keys(files).map((file) => [file, "main side\n"])), "main");
  git(repo, ["checkout", "-q", "feature"]);
  const merge = git(repo, ["merge", "main"], { allowFailure: true });
  assert.notEqual(merge.status, 0);
  commit(repo, files, "merge main");
}

function run(repo, args = ["--base", "main"], env = {}) {
  const result = spawnSync("node", [SCRIPT, ...args], { cwd: repo, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], env: { ...process.env, ...env } });
  return { status: result.status, out: result.stdout, err: result.stderr };
}

function featureWith(files, base) {
  const repo = newRepo(base);
  git(repo, ["checkout", "-q", "-b", "feature"]);
  commit(repo, files, "feature");
  return repo;
}

before(() => {
  dir = fs.mkdtempSync(path.join(os.tmpdir(), "conflict-markers-"));
});

after(() => {
  fs.rmSync(dir, { recursive: true, force: true });
});

test("a merge that leaves markers in a markdown file and a json file exits 1 naming both", () => {
  const repo = newRepo({ "docs/a.md": "a\n", "data/b.json": "{}\n" });
  conflictedMerge(repo, { "docs/a.md": `# A\n${MARKED}`, "data/b.json": '{\n<<<<<<< HEAD\n"a": 1\n=======\n"a": 2\n>>>>>>> main\n}\n' });
  const result = run(repo);
  assert.equal(result.status, 1);
  assert.match(result.out, /^docs\/a\.md:3: /m);
  assert.match(result.out, /^docs\/a\.md:5: /m);
  assert.match(result.out, /^docs\/a\.md:7: /m);
  assert.match(result.out, /^data\/b\.json:2: /m);
  assert.match(result.out, /^data\/b\.json:4: /m);
  assert.match(result.out, /^data\/b\.json:6: /m);
});

test("a clean merge exits 0", () => {
  const repo = newRepo({ "docs/a.md": "a\n" });
  git(repo, ["checkout", "-q", "-b", "feature"]);
  commit(repo, { "docs/b.md": "b\n" });
  git(repo, ["checkout", "-q", "main"]);
  commit(repo, { "docs/c.md": "c\n" });
  git(repo, ["checkout", "-q", "feature"]);
  git(repo, ["merge", "-q", "--no-edit", "main"]);
  const result = run(repo);
  assert.equal(result.status, 0);
  assert.match(result.out, /1 file\(s\) checked/);
});

test("an allowlisted path passes and an unlisted one still fails", () => {
  const repo = featureWith({ "docs/example.md": MARKED, "docs/other.md": MARKED, [ALLOWLIST]: "docs/example.md\n" }, { "README.md": "r\n", [ALLOWLIST]: "" });
  const result = run(repo);
  assert.equal(result.status, 1);
  assert.doesNotMatch(result.out, /docs\/example\.md/);
  assert.match(result.out, /^docs\/other\.md:2: /m);
});

test("markers in a file the branch did not change are not reported", () => {
  const repo = newRepo({ "docs/old.md": MARKED });
  git(repo, ["checkout", "-q", "-b", "feature"]);
  commit(repo, { "docs/new.md": "new\n" });
  const result = run(repo);
  assert.equal(result.status, 0);
  assert.doesNotMatch(result.out, /old\.md/);
});

test("a deleted file is not read", () => {
  const repo = newRepo({ "docs/old.md": MARKED });
  git(repo, ["checkout", "-q", "-b", "feature"]);
  fs.rmSync(path.join(repo, "docs/old.md"));
  commit(repo, {});
  assert.equal(run(repo).status, 0);
});

test("a renamed file with markers is reported under its new name", () => {
  const repo = newRepo({ "docs/old.md": `${MARKED}${"x\n".repeat(20)}` });
  git(repo, ["checkout", "-q", "-b", "feature"]);
  git(repo, ["mv", "docs/old.md", "docs/new.md"]);
  commit(repo, {});
  const result = run(repo);
  assert.equal(result.status, 1);
  assert.match(result.out, /^docs\/new\.md:2: /m);
});

test("a setext underline alone passes and a lone divider is not a conflict", () => {
  const repo = featureWith({ "docs/a.md": "Title\n=======\n\ntext\n", "docs/b.md": "<<<<<<< HEAD\nx\n=======\ny\n" }, { "README.md": "r\n" });
  const result = run(repo);
  assert.equal(result.status, 1);
  assert.doesNotMatch(result.out, /docs\/a\.md/);
  assert.match(result.out, /^docs\/b\.md:1: /m);
  assert.doesNotMatch(result.out, /^docs\/b\.md:3: /m);
});

test("a setext underline in a file that also holds a full conflict is reported", () => {
  const repo = featureWith({ "docs/a.md": `Title\n=======\n${MARKED}` }, { "README.md": "r\n" });
  const result = run(repo);
  assert.match(result.out, /^docs\/a\.md:2: /m);
  assert.match(result.out, /^docs\/a\.md:6: /m);
});

test("a lone closing marker is reported", () => {
  const repo = featureWith({ "docs/a.md": "x\n>>>>>>> main\n" }, { "README.md": "r\n" });
  const result = run(repo);
  assert.equal(result.status, 1);
  assert.match(result.out, /^docs\/a\.md:2: /m);
});

test("only the exact marker shapes match", () => {
  const lines = ["<<<<<<", "<<<<<<<<", ">>>>>>", ">>>>>>>>", "<<<<<<<label", ">>>>>>>label", "======= x", "========", "======", " <<<<<<< HEAD", "x <<<<<<< HEAD", "=======x", "<<<<<<< ", ">>>>>>> "];
  const repo = featureWith({ "docs/a.md": `<<<<<<< HEAD\n=======\n>>>>>>> m\n${lines.join("\n")}\n` }, { "README.md": "r\n" });
  const result = run(repo);
  const reported = result.out.split("\n").filter((line) => line.startsWith("docs/a.md:"));
  assert.deepEqual(reported.map((line) => Number(line.split(":")[1])), [1, 2, 3, 16, 17]);
});

test("a marker with a carriage return is reported", () => {
  const repo = featureWith({ "docs/a.md": "<<<<<<< HEAD\r\n=======\r\n>>>>>>> m\r\n" }, { "README.md": "r\n" });
  const result = run(repo);
  assert.equal(result.status, 1);
  assert.match(result.out, /^docs\/a\.md:2: /m);
});

test("a file of exactly 4 MiB is scanned and one byte more is skipped", () => {
  const limit = 4 * 1024 * 1024;
  const padded = (size) => {
    const head = "<<<<<<< HEAD\n";
    return head + "a".repeat(size - head.length);
  };
  const exact = featureWith({ "big.txt": padded(limit) }, { "README.md": "r\n" });
  assert.equal(run(exact).status, 1);
  const over = featureWith({ "big.txt": padded(limit + 1) }, { "README.md": "r\n" });
  assert.equal(run(over).status, 0);
});

test("a binary file is skipped", () => {
  const repo = featureWith({ "data.bin": Buffer.concat([Buffer.from("<<<<<<< HEAD\n"), Buffer.from([0, 7, 9])]) }, { "README.md": "r\n" });
  assert.equal(run(repo).status, 0);
});

test("the default base is origin/main and a missing base fails", () => {
  const clean = featureWith({ "docs/a.md": "a\n" }, { "README.md": "r\n" });
  assert.notEqual(run(clean, []).status, 0);
  const repo = featureWith({ "docs/a.md": MARKED }, { "README.md": "r\n" });
  git(repo, ["update-ref", "refs/remotes/origin/main", "main"]);
  assert.equal(run(repo, []).status, 1);
});

test("markers committed on the base after the branch point are not reported", () => {
  const repo = newRepo({ "docs/old.md": MARKED });
  git(repo, ["checkout", "-q", "-b", "feature"]);
  commit(repo, { "docs/b.md": "b\n" });
  git(repo, ["checkout", "-q", "main"]);
  commit(repo, { "docs/old.md": `${MARKED}more\n` });
  git(repo, ["checkout", "-q", "feature"]);
  assert.equal(run(repo).status, 0);
});

test("base mode reads the commit, not the index", () => {
  const repo = featureWith({ "docs/a.md": "a\n" }, { "README.md": "r\n" });
  write(repo, { "docs/a.md": MARKED });
  git(repo, ["add", "docs/a.md"]);
  assert.equal(run(repo).status, 0);
});

test("unknown arguments print usage and exit 2", () => {
  const repo = newRepo();
  for (const args of [["--bogus"], ["--base"], ["--staged", "x"], ["--base", "a", "b"]]) {
    const result = run(repo, args);
    assert.equal(result.status, 2);
    assert.match(result.err, /usage: /);
  }
});

test("staged mode reads the index and ignores the working tree", () => {
  const repo = newRepo();
  write(repo, { "docs/a.md": MARKED });
  git(repo, ["add", "docs/a.md"]);
  write(repo, { "docs/a.md": "fixed\n" });
  const staged = run(repo, ["--staged"]);
  assert.equal(staged.status, 1);
  assert.match(staged.out, /^docs\/a\.md:2: /m);
  git(repo, ["add", "docs/a.md"]);
  assert.equal(run(repo, ["--staged"]).status, 0);
});

test("staged mode follows IQLEB_STAGED_INDEX", () => {
  const repo = newRepo();
  const index = path.join(repo, ".git", "alt-index");
  fs.copyFileSync(path.join(repo, ".git", "index"), index);
  write(repo, { "docs/a.md": MARKED });
  const add = spawnSync("git", ["add", "docs/a.md"], { cwd: repo, env: { ...process.env, GIT_INDEX_FILE: index }, encoding: "utf8" });
  assert.equal(add.status, 0, add.stderr);
  assert.equal(run(repo, ["--staged"]).status, 0);
  assert.equal(run(repo, ["--staged"], { IQLEB_STAGED_INDEX: index }).status, 1);
});

test("the pre-commit hook refuses a commit that stages a marker", () => {
  const repo = newRepo();
  for (const file of [".githooks/pre-commit", "scripts/ci/conflict-markers.mjs", "scripts/ci/staged-guard.mjs", "scripts/ci/protected-paths.mjs", "scripts/ci/locked-tests.mjs", "scripts/ci/comment-only.mjs", ".agents/policy/changed-files.mjs"]) {
    write(repo, { [file]: fs.readFileSync(path.join(ROOT, file), "utf8") });
  }
  fs.chmodSync(path.join(repo, ".githooks/pre-commit"), 0o755);
  commit(repo, {}, "tooling");
  git(repo, ["config", "core.hooksPath", ".githooks"]);
  write(repo, { "docs/a.md": MARKED });
  git(repo, ["add", "docs/a.md"]);
  const result = git(repo, ["commit", "-q", "-m", "markers"], { allowFailure: true });
  assert.notEqual(result.status, 0);
  const output = result.stdout + result.stderr;
  assert.match(output, /^docs\/a\.md:2: /m);
  assert.match(output, /PRE-COMMIT GATE FAILED/);
  assert.equal(git(repo, ["rev-list", "--count", "HEAD"]).stdout.trim(), "2");
});

test("an unresolvable base prints one refusal line with the fix and exits 2", () => {
  for (const base of ["nope", "origin/nope", "no such ref"]) {
    const result = run(featureWith({ "docs/a.md": "a\n" }, { "README.md": "r\n" }), ["--base", base]);
    assert.equal(result.status, 2);
    assert.equal(result.out, "");
    assert.equal(result.err.trim().split("\n").length, 1);
    assert.ok(result.err.startsWith(`conflict-markers: cannot compute the changed files against ${base}: `));
    assert.match(result.err, /; fetch it, for example 'git fetch origin /);
    assert.doesNotMatch(result.err, /Command failed|node:internal|at .*\(/);
  }
});

test("a shallow clone without a merge base prints one refusal line with the fix and exits 2", () => {
  const origin = newRepo({ "README.md": "r\n" });
  commit(origin, { "docs/a.md": "a\n" }, "second");
  git(origin, ["checkout", "-q", "-b", "feature"]);
  commit(origin, { "docs/b.md": "b\n" }, "third");
  const clone = path.join(dir, `clone${counter++}`);
  git(dir, ["clone", "-q", "--depth", "1", "--no-single-branch", `file://${origin}`, clone]);
  git(clone, ["checkout", "-q", "feature"]);
  git(clone, ["update-ref", "refs/heads/base", "origin/main"]);
  const result = run(clone, ["--base", "base"]);
  assert.equal(result.status, 2);
  assert.equal(result.err.trim().split("\n").length, 1);
  assert.match(result.err, /^conflict-markers: cannot compute the changed files against base: .*; the clone is shallow, run 'git fetch --unshallow'\n$/);
});

test("a detached head still checks the changed files", () => {
  const repo = featureWith({ "docs/a.md": MARKED }, { "README.md": "r\n" });
  git(repo, ["checkout", "-q", "--detach"]);
  assert.equal(run(repo).status, 1);
});

test("a changed file over the cap prints a skip line and keeps the exit code", () => {
  const size = 5 * 1024 * 1024;
  const repo = featureWith({ "big.txt": `<<<<<<< HEAD\n${"a".repeat(size)}` }, { "README.md": "r\n" });
  const result = run(repo);
  assert.equal(result.status, 0);
  assert.equal(result.err.trim(), `conflict-markers: skipped big.txt (${size + 13} bytes, over the 4 MiB cap)`);
  const marked = featureWith({ "big.txt": `a${"a".repeat(size)}`, "docs/a.md": MARKED }, { "README.md": "r\n" });
  const mixed = run(marked);
  assert.equal(mixed.status, 1);
  assert.match(mixed.err, /skipped big\.txt/);
});

test("a file of exactly 4 MiB prints no skip line", () => {
  const repo = featureWith({ "big.txt": "a".repeat(4 * 1024 * 1024) }, { "README.md": "r\n" });
  assert.doesNotMatch(run(repo).err, /skipped/);
});

test("the fetch hint drops the origin prefix and keeps a bare base name", () => {
  const repo = featureWith({ "docs/a.md": "a\n" }, { "README.md": "r\n" });
  assert.match(run(repo, ["--base", "origin/nope"]).err, /; fetch it, for example 'git fetch origin nope'\n$/);
  assert.match(run(repo, ["--base", "nope"]).err, /; fetch it, for example 'git fetch origin nope'\n$/);
  assert.match(run(repo, ["--base", "up/nope"]).err, /; fetch it, for example 'git fetch origin up\/nope'\n$/);
});

test("a staged listing failure names the index and does not tell the user to fetch a base", () => {
  const repo = newRepo();
  const garbage = path.join(dir, `garbage${counter++}`);
  fs.writeFileSync(garbage, "not an index\n");
  const result = run(repo, ["--staged"], { IQLEB_STAGED_INDEX: garbage });
  assert.equal(result.status, 2);
  assert.equal(result.err.trim().split("\n").length, 1);
  assert.match(result.err, /^conflict-markers: cannot compute the changed files against the index: .*; check the ref and the repository\n$/);
  assert.doesNotMatch(result.err, /origin\/main|fetch/);
});

test("a staged listing failure in a shallow clone gives the shallow fix", () => {
  const origin = newRepo({ "README.md": "r\n" });
  commit(origin, { "docs/a.md": "a\n" }, "second");
  const clone = path.join(dir, `clone${counter++}`);
  git(dir, ["clone", "-q", "--depth", "1", `file://${origin}`, clone]);
  const garbage = path.join(dir, `garbage${counter++}`);
  fs.writeFileSync(garbage, "not an index\n");
  const result = run(clone, ["--staged"], { IQLEB_STAGED_INDEX: garbage });
  assert.equal(result.status, 2);
  assert.match(result.err, /against the index: .*; the clone is shallow, run 'git fetch --unshallow'\n$/);
});
