import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { clean } from "./agent-worktree.mjs";

const git = (cwd, ...args) =>
  execFileSync("git", ["-c", "user.name=t", "-c", "user.email=t@t", ...args], {
    cwd,
    encoding: "utf8",
    stdio: ["ignore", "pipe", "pipe"],
    env: { ...process.env, GIT_CONFIG_PARAMETERS: undefined },
  }).trim();

function repo(t) {
  const root = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "awc-")));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  git(root, "init", "-q", "--bare", "-b", "main", "origin.git");
  git(root, "clone", "-q", "origin.git", "Iqleb");
  const primary = path.join(root, "Iqleb");
  fs.writeFileSync(path.join(primary, ".gitignore"), "node_modules\n.claude/worktrees\n");
  git(primary, "add", ".");
  git(primary, "commit", "-qm", "init");
  git(primary, "push", "-q", "origin", "HEAD:main");
  const store = path.join(primary, "node_modules");
  fs.mkdirSync(store);
  fs.writeFileSync(path.join(store, "keep.txt"), "keep");
  return { root, primary, store, nest: path.join(primary, ".claude", "worktrees") };
}

function branchAt(primary, name, merged) {
  git(primary, "switch", "-q", "-c", name, "origin/main");
  fs.writeFileSync(path.join(primary, `${name}.txt`), name);
  git(primary, "add", ".");
  git(primary, "commit", "-qm", name);
  if (merged) {
    git(primary, "push", "-q", "origin", `${name}:main`);
    git(primary, "fetch", "-q", "origin");
  }
  git(primary, "switch", "-q", "--detach", "origin/main");
}

function orphan(primary, dir, store) {
  git(primary, "worktree", "add", "-q", "--detach", dir, "origin/main");
  fs.symlinkSync(store, path.join(dir, "node_modules"), "junction");
  fs.writeFileSync(path.join(dir, "scratch.txt"), "scratch");
  fs.rmSync(path.join(primary, ".git", "worktrees", path.basename(dir)), { recursive: true, force: true });
}

const branches = (primary) => git(primary, "for-each-ref", "--format=%(refname:short)", "refs/heads").split("\n").filter(Boolean);

test("clean is a dry run unless --apply is given", (t) => {
  const { root, primary, store, nest } = repo(t);
  branchAt(primary, "done", true);
  const gone = path.join(nest, "gone");
  orphan(primary, gone, store);

  const report = clean(primary);

  assert.match(report, /^dry run: nothing changed/m);
  assert.match(report, /^branch done: would delete \(merged into origin\/main\)$/m);
  assert.match(report, new RegExp(`^directory ${gone.replace(/[\\^$.*+?()[\]{}|]/g, "\\$&")}: would remove \\(its git directory .+ is gone\\)$`, "m"));
  assert.deepEqual(branches(primary), ["done", "main"]);
  assert.equal(fs.existsSync(path.join(gone, "scratch.txt")), true);
  assert.equal(fs.existsSync(root), true);
});

test("clean --apply deletes merged branches and orphaned directories without following links", (t) => {
  const { root, primary, store, nest } = repo(t);
  branchAt(primary, "done", true);
  const gone = path.join(nest, "gone");
  orphan(primary, gone, store);
  const sibling = path.join(root, "Iqleb-issue-9");
  orphan(primary, sibling, store);

  const report = clean(primary, { apply: true });

  assert.match(report, /^applied$/m);
  assert.match(report, /^branch done: deleted$/m);
  assert.equal(fs.existsSync(gone), false);
  assert.equal(fs.existsSync(sibling), false);
  assert.equal(fs.readFileSync(path.join(store, "keep.txt"), "utf8"), "keep");
  assert.deepEqual(branches(primary), ["main"]);
});

test("clean keeps unmerged branches, checked-out branches and main", (t) => {
  const { primary, nest } = repo(t);
  branchAt(primary, "open", false);
  branchAt(primary, "busy", true);
  git(primary, "worktree", "add", "-q", path.join(nest, "busy"), "busy");

  const report = clean(primary, { apply: true });

  assert.doesNotMatch(report, /^branch (open|busy|main):/m);
  assert.deepEqual(branches(primary), ["busy", "main", "open"]);
});

test("clean keeps registered worktrees, dirty or not, and directories that are not orphaned worktrees", (t) => {
  const { root, primary, nest } = repo(t);
  const dirty = path.join(nest, "dirty");
  git(primary, "worktree", "add", "-q", "--detach", dirty, "origin/main");
  fs.writeFileSync(path.join(dirty, "draft.txt"), "draft");
  const sibling = path.join(root, "Iqleb-issue-8");
  git(primary, "worktree", "add", "-q", "--detach", sibling, "origin/main");
  const outDir = path.join(nest, "verify-7-out");
  fs.mkdirSync(outDir, { recursive: true });
  fs.writeFileSync(path.join(outDir, "verdict.txt"), "verdict");
  const clone = path.join(nest, "clone");
  git(root, "clone", "-q", "origin.git", clone);
  const moved = path.join(nest, "moved");
  git(primary, "worktree", "add", "-q", "--detach", path.join(root, "elsewhere"), "origin/main");
  fs.renameSync(path.join(root, "elsewhere"), moved);

  const report = clean(primary, { apply: true });

  assert.equal(fs.readFileSync(path.join(dirty, "draft.txt"), "utf8"), "draft");
  assert.equal(fs.existsSync(sibling), true);
  assert.equal(fs.readFileSync(path.join(outDir, "verdict.txt"), "utf8"), "verdict");
  assert.equal(fs.existsSync(path.join(clone, ".git")), true);
  assert.equal(fs.existsSync(moved), true);
  assert.match(report, /verify-7-out: kept \(not an orphaned worktree\)$/m);
  assert.match(report, /moved: repaired \(a moved worktree whose git directory still exists\)$/m);
  assert.equal(git(primary, "worktree", "list", "--porcelain").split(/\r?\n/).includes(`worktree ${moved.replaceAll(path.sep, "/")}`), true);
  assert.doesNotMatch(report, /dirty:/);
});

test("clean prunes worktree entries whose directory is gone", (t) => {
  const { root, primary } = repo(t);
  const lost = path.join(root, "lost");
  git(primary, "worktree", "add", "-q", "--detach", lost, "origin/main");
  fs.rmSync(lost, { recursive: true, force: true });

  assert.match(clean(primary), /^worktree prune: Removing worktrees\/lost/m);
  assert.match(git(primary, "worktree", "list", "--porcelain"), /lost/);
  clean(primary, { apply: true });
  assert.doesNotMatch(git(primary, "worktree", "list", "--porcelain"), /lost/);
});

test("clean keeps a merged branch checked out in a worktree whose directory is gone", (t) => {
  const { root, primary } = repo(t);
  branchAt(primary, "done", true);
  const lost = path.join(root, "lost");
  git(primary, "worktree", "add", "-q", lost, "done");
  fs.rmSync(lost, { recursive: true, force: true });

  assert.doesNotMatch(clean(primary, { apply: true }), /^branch done:/m);
  assert.match(clean(primary, { apply: true }), /^branch done: deleted$/m);
});

test("the dry run of a moved worktree says it would be repaired and not pruned", (t) => {
  const { root, primary, nest } = repo(t);
  fs.mkdirSync(nest, { recursive: true });
  const moved = path.join(nest, "moved");
  git(primary, "worktree", "add", "-q", "--detach", path.join(root, "elsewhere"), "origin/main");
  fs.renameSync(path.join(root, "elsewhere"), moved);

  const report = clean(primary);

  assert.match(report, /moved: would repair/m);
  assert.doesNotMatch(report, /^worktree prune: .*elsewhere/m);
});

test("clean removes links and leftovers finish recorded, but not a clone that reused a leftover path", (t) => {
  const { root, primary, store, nest } = repo(t);
  fs.mkdirSync(nest, { recursive: true });
  const link = path.join(nest, "link");
  fs.symlinkSync(store, link, "junction");
  const leftover = path.join(root, "Iqleb-issue-5");
  fs.mkdirSync(path.join(leftover, "target"), { recursive: true });
  const reused = path.join(root, "Iqleb-issue-6");
  git(root, "clone", "-q", "origin.git", reused);
  fs.writeFileSync(path.join(primary, ".git", "iqleb-agent-leftovers"), `me\t${leftover}\nme\t${reused}\n`);

  const report = clean(primary, { apply: true });

  assert.equal(fs.existsSync(link), false);
  assert.equal(fs.existsSync(leftover), false);
  assert.equal(fs.existsSync(path.join(reused, ".git")), true);
  assert.equal(fs.readFileSync(path.join(store, "keep.txt"), "utf8"), "keep");
  assert.match(report, /Iqleb-issue-6: kept \(a separate repository\)$/m);
  assert.equal(fs.readFileSync(path.join(primary, ".git", "iqleb-agent-leftovers"), "utf8"), `me\t${reused}\n`);
});

test("clean keeps a worktree whose own repository is missing", (t) => {
  const { root, primary, nest } = repo(t);
  const other = path.join(root, "other");
  git(root, "clone", "-q", "origin.git", other);
  const foreign = path.join(nest, "foreign");
  git(other, "worktree", "add", "-q", "--detach", foreign, "origin/main");
  fs.writeFileSync(path.join(foreign, "draft.txt"), "draft");
  fs.renameSync(other, path.join(root, "away"));

  assert.match(clean(primary, { apply: true }), /foreign: kept \(a worktree of another repository\)$/m);
  assert.equal(fs.readFileSync(path.join(foreign, "draft.txt"), "utf8"), "draft");
});

test("clean keeps a moved worktree whose relative git directory no longer resolves", (t) => {
  const { root, primary, nest } = repo(t);
  const elsewhere = path.join(root, "elsewhere");
  git(primary, "worktree", "add", "-q", "--detach", elsewhere, "origin/main");
  fs.rmSync(path.join(elsewhere, ".git"));
  fs.writeFileSync(path.join(elsewhere, ".git"), "gitdir: ../Iqleb/.git/worktrees/elsewhere\n");
  fs.writeFileSync(path.join(elsewhere, "draft.txt"), "draft");
  fs.mkdirSync(nest, { recursive: true });
  const moved = path.join(nest, "moved");
  fs.renameSync(elsewhere, moved);

  clean(primary, { apply: true });

  assert.equal(fs.readFileSync(path.join(moved, "draft.txt"), "utf8"), "draft");
});

test("clean leaves a worktree registered where it is when a copy of it exists", (t) => {
  const { root, primary, nest } = repo(t);
  const original = path.join(root, "original");
  git(primary, "worktree", "add", "-q", "--detach", original, "origin/main");
  fs.cpSync(original, path.join(nest, "copy"), { recursive: true });
  const before = git(primary, "worktree", "list", "--porcelain");

  const report = clean(primary, { apply: true });

  assert.match(report, /copy: kept \(a copy of a registered worktree\)$/m);
  assert.equal(git(primary, "worktree", "list", "--porcelain"), before);
});

test("clean compares with the remote main when a local branch is named origin/main", (t) => {
  const { primary } = repo(t);
  branchAt(primary, "open", false);
  git(primary, "update-ref", "refs/heads/origin/main", "refs/heads/open");

  clean(primary, { apply: true });

  assert.equal(branches(primary).includes("open"), true);
});

test("clean handles branches that share their name with a tag", (t) => {
  const { primary } = repo(t);
  branchAt(primary, "done", true);
  git(primary, "tag", "done");
  git(primary, "tag", "main");

  const report = clean(primary, { apply: true });

  assert.match(report, /^branch done: deleted$/m);
  assert.doesNotMatch(report, /^branch (heads\/)?main:/m);
});

test("clean keeps merged branches that a bisect or rebase returns to", (t) => {
  const { primary, nest } = repo(t);
  for (const name of ["bisected", "rebased", "applied"]) git(primary, "branch", name, "origin/main");
  const tree = path.join(nest, "busy");
  git(primary, "worktree", "add", "-q", "--detach", tree, "origin/main");
  const admin = git(tree, "rev-parse", "--absolute-git-dir");
  fs.writeFileSync(path.join(primary, ".git", "BISECT_START"), "bisected\n");
  for (const [state, name] of [["rebase-merge", "rebased"], ["rebase-apply", "applied"]]) {
    fs.mkdirSync(path.join(admin, state));
    fs.writeFileSync(path.join(admin, state, "head-name"), `refs/heads/${name}\n`);
  }

  clean(primary, { apply: true });

  assert.deepEqual(branches(primary), ["applied", "bisected", "main", "rebased"]);
});

test("clean finishes a removal that failed halfway when it is run again", (t) => {
  const { primary, store, nest } = repo(t);
  const gone = path.join(nest, "gone");
  orphan(primary, gone, store);
  const blocked = t.mock.method(fs, "rmSync", () => {
    fs.unlinkSync(path.join(gone, ".git"));
    throw Object.assign(new Error("blocked"), { code: "EACCES" });
  });
  assert.match(clean(primary, { apply: true }), /gone: kept \(EACCES/m);
  blocked.mock.restore();

  assert.match(clean(primary, { apply: true }), /gone: removed \(recorded as a leftover\)$/m);
  assert.equal(fs.existsSync(gone), false);
});

test("clean keeps a worktree of another repository under .claude/worktrees", (t) => {
  const { root, primary, nest } = repo(t);
  const other = path.join(root, "other");
  git(root, "clone", "-q", "origin.git", other);
  const foreign = path.join(nest, "foreign");
  git(other, "worktree", "add", "-q", "--detach", foreign, "origin/main");
  fs.writeFileSync(path.join(foreign, "draft.txt"), "draft");

  assert.match(clean(primary, { apply: true }), /foreign: kept \(a worktree of another repository\)$/m);
  assert.equal(fs.readFileSync(path.join(foreign, "draft.txt"), "utf8"), "draft");
});

test("clean drops already-deleted leftovers and removes dangling symlink leftovers", (t) => {
  const { root, primary } = repo(t);
  const missing = path.join(root, "gone-already");
  const dangling = path.join(root, "dangling-leftover");
  fs.symlinkSync(path.join(root, "no-such-target"), dangling);
  const kept = path.join(root, "reused-after-delete");
  git(root, "clone", "-q", "origin.git", kept);
  fs.writeFileSync(path.join(primary, ".git", "iqleb-agent-leftovers"), `me\t${missing}\nme\t${dangling}\nme\t${kept}\n`);

  clean(primary, { apply: true });

  assert.throws(() => fs.lstatSync(dangling), { code: "ENOENT" });
  assert.equal(fs.readFileSync(path.join(primary, ".git", "iqleb-agent-leftovers"), "utf8"), `me\t${kept}\n`);
});
