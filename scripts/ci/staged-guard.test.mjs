import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";

const SCRIPT = path.resolve(import.meta.dirname, "staged-guard.mjs");
const ALLOWLIST = ".agents/policy/large-file-allowlist.txt";
const MIB = 1024 * 1024;

function git(cwd, ...args) {
  return execFileSync("git", args, { cwd, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
}

function repo(t) {
  const cwd = mkdtempSync(path.join(os.tmpdir(), "staged-guard-"));
  t.after(() => rmSync(cwd, { recursive: true, force: true }));
  git(cwd, "init", "-q", "-b", "main");
  git(cwd, "config", "user.email", "t@example.com");
  git(cwd, "config", "user.name", "t");
  git(cwd, "config", "commit.gpgsign", "false");
  write(cwd, "README.md", "hello\n");
  git(cwd, "add", "-A");
  git(cwd, "commit", "-q", "-m", "init");
  git(cwd, "update-ref", "refs/remotes/origin/main", "HEAD");
  return cwd;
}

function write(cwd, file, content) {
  const full = path.join(cwd, file);
  mkdirSync(path.dirname(full), { recursive: true });
  writeFileSync(full, content);
}

function guard(cwd, args = [], env = {}) {
  const result = spawnSync("node", [SCRIPT, ...args], {
    cwd,
    encoding: "utf8",
    stdio: ["ignore", "pipe", "pipe"],
    env: { ...process.env, ...env },
  });
  return { status: result.status, out: result.stdout + result.stderr };
}

function stage(cwd, file, content = "x\n") {
  write(cwd, file, content);
  git(cwd, "add", "-f", "--", file);
}

test("accepts an ordinary staged file", (t) => {
  const cwd = repo(t);
  stage(cwd, "docs/notes.md");
  assert.equal(guard(cwd).status, 0);
});

test("accepts a clean index", (t) => {
  assert.equal(guard(repo(t)).status, 0);
});

test("refuses a staged file over 1 MiB and names the file and size", (t) => {
  const cwd = repo(t);
  stage(cwd, "big/blob.bin", Buffer.alloc(2 * MIB, 1));
  const { status, out } = guard(cwd);
  assert.equal(status, 1);
  assert.match(out, /big\/blob\.bin/);
  assert.match(out, /2097152/);
});

test("accepts a file of exactly 1 MiB and refuses one byte more", (t) => {
  const cwd = repo(t);
  stage(cwd, "a.bin", Buffer.alloc(MIB, 1));
  assert.equal(guard(cwd).status, 0);
  stage(cwd, "b.bin", Buffer.alloc(MIB + 1, 1));
  const { status, out } = guard(cwd);
  assert.equal(status, 1);
  assert.match(out, /b\.bin/);
  assert.doesNotMatch(out, /a\.bin/);
});

test("refuses a modified file that grew past 1 MiB", (t) => {
  const cwd = repo(t);
  stage(cwd, "grow.bin", "small\n");
  git(cwd, "commit", "-q", "-m", "small");
  stage(cwd, "grow.bin", Buffer.alloc(2 * MIB, 2));
  assert.equal(guard(cwd).status, 1);
});

test("accepts a deleted large file", (t) => {
  const cwd = repo(t);
  stage(cwd, "gone.bin", Buffer.alloc(2 * MIB, 1));
  git(cwd, "commit", "-q", "-m", "big");
  git(cwd, "rm", "-q", "gone.bin");
  assert.equal(guard(cwd).status, 0);
});

test("accepts a large file listed in the allowlist and still refuses others", (t) => {
  const cwd = repo(t);
  write(cwd, ALLOWLIST, "fixtures/big.bin\n\n");
  git(cwd, "add", "-f", ALLOWLIST);
  stage(cwd, "fixtures/big.bin", Buffer.alloc(2 * MIB, 1));
  assert.equal(guard(cwd).status, 0);
  stage(cwd, "fixtures/other.bin", Buffer.alloc(2 * MIB, 1));
  const { status, out } = guard(cwd);
  assert.equal(status, 1);
  assert.match(out, /fixtures\/other\.bin/);
  assert.doesNotMatch(out, /fixtures\/big\.bin/);
});

test("an empty allowlist file allows nothing", (t) => {
  const cwd = repo(t);
  write(cwd, ALLOWLIST, "");
  stage(cwd, "big.bin", Buffer.alloc(2 * MIB, 1));
  assert.equal(guard(cwd).status, 1);
});

test("the allowlist does not exempt build output paths", (t) => {
  const cwd = repo(t);
  write(cwd, ALLOWLIST, "target/x.txt\n");
  stage(cwd, "target/x.txt");
  assert.equal(guard(cwd).status, 1);
});

for (const file of [
  "target/debug/x.txt",
  "target-base/x.rlib",
  "target-old/sub/x.txt",
  "foo/node_modules/a.js",
  "dist/a.js",
  "core/dist/deep/a.js",
  "target",
  "sub/node_modules",
  "node_modules",
  "sub/dist",
  "x.rlib",
  "x.rmeta",
  "x.so",
  "x.dylib",
  "x.dll",
  "x.exe",
  "x.pdb",
  "x.o",
  "x.a",
  "Target/o",
  "TARGET/debug/x.txt",
  "Target-Base/x.txt",
  "NODE_MODULES/i.js",
  "Node_Modules/i.js",
  "Dist/o.js",
  "DIST/o.js",
  "sub/Dist",
  "Target",
  "APP.EXE",
  "LIB.DLL",
  "x.Rlib",
  "x.RMETA",
  "lib.SO",
  "lib.Dylib",
  "x.PDB",
  "x.O",
  "x.A",
]) {
  test(`refuses staged ${file}`, (t) => {
    const cwd = repo(t);
    stage(cwd, file);
    const { status, out } = guard(cwd);
    assert.equal(status, 1);
    assert.ok(out.includes(file), out);
  });
}

for (const file of [
  "docs/target-notes.md",
  "docs/targets/a.md",
  "mytarget/a.md",
  "src/distance.ts",
  "node_modules_notes.md",
  "x.ao",
  "x.soup",
  "libx.rlibs",
  "x.a.md",
  "docs/Distribution.md",
  "docs/Target-notes.md",
  "docs/Targets/a.md",
  "src/Distance.ts",
  "x.Soup",
  "x.EXEC",
]) {
  test(`accepts staged ${file}`, (t) => {
    const cwd = repo(t);
    stage(cwd, file);
    assert.equal(guard(cwd).status, 0);
  });
}

test("reports every offender, one line each", (t) => {
  const cwd = repo(t);
  stage(cwd, "target-base/x.rlib");
  stage(cwd, "dist/a.js");
  stage(cwd, "big.bin", Buffer.alloc(2 * MIB, 1));
  const lines = guard(cwd).out.split("\n").filter((line) => /target-base|dist\/a\.js|big\.bin/.test(line));
  assert.equal(lines.length, 3);
});

test("handles paths with spaces and non-ASCII characters", (t) => {
  const cwd = repo(t);
  stage(cwd, "dist/my file é.js");
  const { status, out } = guard(cwd);
  assert.equal(status, 1);
  assert.ok(out.includes("dist/my file é.js"), out);
});

test("honours IQLEB_STAGED_INDEX", (t) => {
  const cwd = repo(t);
  const index = path.join(cwd, ".git", "alt-index");
  git(cwd, "read-tree", "--index-output=" + index, "HEAD");
  write(cwd, "dist/a.js", "x\n");
  execFileSync("git", ["add", "-f", "dist/a.js"], { cwd, env: { ...process.env, GIT_INDEX_FILE: index } });
  assert.equal(guard(cwd).status, 0);
  assert.equal(guard(cwd, [], { IQLEB_STAGED_INDEX: index }).status, 1);
});

test("runs from a subdirectory", (t) => {
  const cwd = repo(t);
  stage(cwd, "dist/a.js");
  assert.equal(guard(cwd).status, 1);
  mkdirSync(path.join(cwd, "sub"));
  assert.equal(guard(path.join(cwd, "sub")).status, 1);
});

test("--base accepts a clean branch", (t) => {
  const cwd = repo(t);
  stage(cwd, "docs/notes.md");
  git(cwd, "commit", "-q", "-m", "ok");
  assert.equal(guard(cwd, ["--base", "origin/main"]).status, 0);
});

test("--base refuses a branch that committed build output", (t) => {
  const cwd = repo(t);
  stage(cwd, "target-base/x.rlib");
  git(cwd, "commit", "-q", "-m", "bad");
  const { status, out } = guard(cwd, ["--base", "origin/main"]);
  assert.equal(status, 1);
  assert.match(out, /target-base\/x\.rlib/);
});

test("--base accepts a large file that a later commit removes", (t) => {
  const cwd = repo(t);
  stage(cwd, "big.bin", Buffer.alloc(2 * MIB, 1));
  git(cwd, "commit", "-q", "-m", "bad");
  git(cwd, "rm", "-q", "big.bin");
  git(cwd, "commit", "-q", "-m", "remove");
  assert.equal(guard(cwd, ["--base", "origin/main"]).status, 0);
});

test("--base refuses a file added small and grown past 1 MiB in a later commit", (t) => {
  const cwd = repo(t);
  stage(cwd, "big.bin", "tiny\n");
  git(cwd, "commit", "-q", "-m", "small");
  stage(cwd, "big.bin", Buffer.alloc(2 * MIB, 1));
  git(cwd, "commit", "-q", "-m", "grow");
  const { status, out } = guard(cwd, ["--base", "origin/main"]);
  assert.equal(status, 1);
  assert.match(out, /big\.bin: 2097152 bytes/);
});

test("--base accepts a file added large and shrunk in a later commit", (t) => {
  const cwd = repo(t);
  stage(cwd, "big.bin", Buffer.alloc(2 * MIB, 1));
  git(cwd, "commit", "-q", "-m", "big");
  stage(cwd, "big.bin", "tiny\n");
  git(cwd, "commit", "-q", "-m", "shrink");
  assert.equal(guard(cwd, ["--base", "origin/main"]).status, 0);
});

test("--base refuses a renamed file whose new path is build output", (t) => {
  const cwd = repo(t);
  stage(cwd, "lib.txt", "x\n");
  git(cwd, "commit", "-q", "-m", "add");
  git(cwd, "update-ref", "refs/remotes/origin/main", "HEAD");
  git(cwd, "mv", "lib.txt", "lib.dll");
  git(cwd, "commit", "-q", "-m", "rename");
  const { status, out } = guard(cwd, ["--base", "origin/main"]);
  assert.equal(status, 1);
  assert.match(out, /lib\.dll/);
});

test("--base accepts a file added and deleted inside the branch", (t) => {
  const cwd = repo(t);
  stage(cwd, "dist/a.js");
  git(cwd, "commit", "-q", "-m", "add");
  git(cwd, "rm", "-q", "-r", "dist");
  git(cwd, "commit", "-q", "-m", "delete");
  assert.equal(guard(cwd, ["--base", "origin/main"]).status, 0);
});

test("--base judges the merged tree of a merge commit", (t) => {
  const cwd = repo(t);
  git(cwd, "checkout", "-q", "-b", "side");
  stage(cwd, "side.bin", "tiny\n");
  git(cwd, "commit", "-q", "-m", "side small");
  git(cwd, "checkout", "-q", "main");
  stage(cwd, "main.txt", "x\n");
  git(cwd, "commit", "-q", "-m", "main");
  git(cwd, "checkout", "-q", "side");
  stage(cwd, "side.bin", Buffer.alloc(2 * MIB, 1));
  git(cwd, "commit", "-q", "-m", "side grow");
  git(cwd, "merge", "-q", "--no-ff", "-m", "merge", "main");
  const { status, out } = guard(cwd, ["--base", "origin/main"]);
  assert.equal(status, 1);
  assert.match(out, /side\.bin/);
});

test("staged and --base modes agree on the same final tree", (t) => {
  for (const [file, content, status] of [
    ["big.bin", Buffer.alloc(2 * MIB, 1), 1],
    ["small.bin", "tiny\n", 0],
    ["APP.EXE", "x\n", 1],
  ]) {
    const cwd = repo(t);
    stage(cwd, file, content);
    const staged = guard(cwd).status;
    git(cwd, "commit", "-q", "-m", "add");
    assert.equal(staged, status);
    assert.equal(guard(cwd, ["--base", "origin/main"]).status, status);
  }
});

test("--base ignores commits already in the base", (t) => {
  const cwd = repo(t);
  stage(cwd, "dist/a.js");
  git(cwd, "commit", "-q", "-m", "bad");
  git(cwd, "update-ref", "refs/remotes/origin/main", "HEAD");
  assert.equal(guard(cwd, ["--base", "origin/main"]).status, 0);
});

test("--base honours the allowlist", (t) => {
  const cwd = repo(t);
  write(cwd, ALLOWLIST, "big.bin\n");
  git(cwd, "add", "-f", ALLOWLIST);
  stage(cwd, "big.bin", Buffer.alloc(2 * MIB, 1));
  git(cwd, "commit", "-q", "-m", "allowed");
  assert.equal(guard(cwd, ["--base", "origin/main"]).status, 0);
});

test("--base ignores changes that landed on the base after the branch point", (t) => {
  const cwd = repo(t);
  stage(cwd, "dist/old.js", "old\n");
  git(cwd, "commit", "-q", "-m", "grandfathered");
  git(cwd, "update-ref", "refs/remotes/origin/main", "HEAD");
  git(cwd, "checkout", "-q", "-b", "topic");
  stage(cwd, "docs/notes.md");
  git(cwd, "commit", "-q", "-m", "topic");
  git(cwd, "checkout", "-q", "main");
  stage(cwd, "dist/old.js", "newer\n");
  git(cwd, "commit", "-q", "-m", "base moves");
  git(cwd, "update-ref", "refs/remotes/origin/main", "HEAD");
  git(cwd, "checkout", "-q", "topic");
  assert.equal(guard(cwd, ["--base", "origin/main"]).status, 0);
});

test("the allowlist compares paths case-sensitively", (t) => {
  const cwd = repo(t);
  write(cwd, ALLOWLIST, "big.bin\n");
  git(cwd, "add", "-f", ALLOWLIST);
  stage(cwd, "BIG.bin", Buffer.alloc(2 * MIB, 1));
  const { status, out } = guard(cwd);
  assert.equal(status, 1);
  assert.match(out, /BIG\.bin/);
});

test("--base with an unknown ref fails", (t) => {
  const cwd = repo(t);
  assert.equal(guard(cwd, ["--base", "origin/nope"]).status, 1);
});

test("usage errors exit 2", (t) => {
  const cwd = repo(t);
  assert.equal(guard(cwd, ["--bogus"]).status, 2);
  assert.equal(guard(cwd, ["--base"]).status, 2);
});

test("ignores a staged submodule entry", (t) => {
  const cwd = repo(t);
  const sha = git(cwd, "rev-parse", "HEAD").trim();
  git(cwd, "update-index", "--add", "--cacheinfo", `160000,${sha},vendor/dist`);
  assert.equal(guard(cwd).status, 0);
});

test("--base refuses a tracked file modified past 1 MiB", (t) => {
  const cwd = repo(t);
  stage(cwd, "grow.bin", "small\n");
  git(cwd, "commit", "-q", "-m", "small");
  git(cwd, "update-ref", "refs/remotes/origin/main", "HEAD");
  stage(cwd, "grow.bin", Buffer.alloc(2 * MIB, 2));
  git(cwd, "commit", "-q", "-m", "grow");
  assert.equal(guard(cwd, ["--base", "origin/main"]).status, 1);
});

test("fails when the object size cannot be read", (t) => {
  const cwd = repo(t);
  git(cwd, "update-index", "--add", "--info-only", "--cacheinfo", `100644,${"1".repeat(40)},docs/notes.md`);
  const { status, out } = guard(cwd);
  assert.equal(status, 1);
  assert.match(out, /STAGED GUARD ERROR/);
});

test("reads full-length object ids for a large blob", (t) => {
  const cwd = repo(t);
  stage(cwd, "big.bin", Buffer.alloc(2 * MIB, 1));
  const bin = mkdtempSync(path.join(os.tmpdir(), "staged-guard-bin-"));
  t.after(() => rmSync(bin, { recursive: true, force: true }));
  const real = execFileSync("which", ["git"], { encoding: "utf8" }).trim();
  writeFileSync(path.join(bin, "git"), `#!/bin/sh\nif [ "$1" = cat-file ]; then while read id; do case "$id" in ????????????????????????????????????????) echo 2097152;; *) echo "$id ambiguous";; esac; done; exit 0; fi\nexec ${real} "$@"\n`, { mode: 0o755 });
  const { status, out } = guard(cwd, [], { PATH: `${bin}${path.delimiter}${process.env.PATH}` });
  assert.equal(status, 1);
  assert.match(out, /big\.bin/);
});

test("the pre-commit hook explains a missing node", (t) => {
  const cwd = repo(t);
  const windows = process.platform === "win32";
  const bin = windows ? path.resolve(git(cwd, "--exec-path").trim(), "../../bin") : mkdtempSync(path.join(os.tmpdir(), "staged-guard-bin-"));
  if (!windows) {
    t.after(() => rmSync(bin, { recursive: true, force: true }));
    symlinkSync(execFileSync("which", ["git"], { encoding: "utf8" }).trim(), path.join(bin, "git"));
  }
  const shell = windows ? path.resolve(bin, "../../usr/bin/bash.exe") : "/bin/bash";
  const hook = path.resolve(import.meta.dirname, "../../.githooks/pre-commit");
  const result = spawnSync(shell, [hook], { cwd, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], env: { PATH: bin, HOME: cwd } });
  assert.equal(result.status, 1);
  assert.match(result.stdout, /node is required by the pre-commit gate/);
});

test("--base refuses a renamed file that is over 1 MiB", (t) => {
  const cwd = repo(t);
  stage(cwd, "old.bin", Buffer.alloc(2 * MIB, 3));
  git(cwd, "commit", "-q", "-m", "big");
  write(cwd, ALLOWLIST, "old.bin\n");
  git(cwd, "add", "-f", ALLOWLIST);
  git(cwd, "commit", "-q", "-m", "allow");
  git(cwd, "update-ref", "refs/remotes/origin/main", "HEAD");
  git(cwd, "mv", "old.bin", "new.bin");
  git(cwd, "commit", "-q", "-m", "rename");
  const { status, out } = guard(cwd, ["--base", "origin/main"]);
  assert.equal(status, 1);
  assert.match(out, /new\.bin/);
});

test("an allowlist with CRLF line endings still matches", (t) => {
  const cwd = repo(t);
  write(cwd, ALLOWLIST, "big.bin\r\nother.bin\r\n");
  git(cwd, "add", "-f", ALLOWLIST);
  stage(cwd, "big.bin", Buffer.alloc(2 * MIB, 1));
  assert.equal(guard(cwd).status, 0);
});
