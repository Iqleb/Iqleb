import assert from "node:assert/strict";
import { execFileSync, spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { Refusal, finish, start } from "./agent-worktree.mjs";
import { removeTree } from "./remove-tree.mjs";

const BRANCH = "feature/issue-7-demo";

const git = (cwd, ...args) =>
  execFileSync("git", ["-c", "user.name=t", "-c", "user.email=t@t", ...args], {
    cwd,
    encoding: "utf8",
    stdio: ["ignore", "pipe", "pipe"],
    env: { ...process.env, GIT_CONFIG_PARAMETERS: undefined },
  }).trim();

function repo(t) {
  const root = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "awt-")));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  git(root, "init", "-q", "--bare", "-b", "main", "origin.git");
  git(path.join(root, "origin.git"), "config", "core.longpaths", "true");
  git(root, "clone", "-q", "origin.git", "Iqleb");
  const primary = path.join(root, "Iqleb");
  git(primary, "config", "core.longpaths", "true");
  fs.writeFileSync(path.join(primary, ".gitignore"), "target\nnode_modules\n.claude/worktrees\n");
  git(primary, "add", ".");
  git(primary, "commit", "-qm", "init");
  git(primary, "push", "-q", "origin", "HEAD:main");
  return { root, primary, worktree: path.join(root, "Iqleb-issue-7") };
}

function commitAndPush(worktree) {
  fs.writeFileSync(path.join(worktree, "change.txt"), "change\n");
  git(worktree, "add", "change.txt");
  git(worktree, "commit", "-qm", "change");
  git(worktree, "push", "-q", "-u", "origin", BRANCH);
}

function mergeIntoMain(primary) {
  git(primary, "fetch", "-q", "origin");
  git(primary, "merge", "-q", "--no-ff", `origin/${BRANCH}`, "-m", "merge");
  git(primary, "push", "-q", "origin", "HEAD:main");
}

const remoteBranch = (primary) => git(primary, "ls-remote", "origin", `refs/heads/${BRANCH}`);

test("finish removes a merged worktree and both branches without following links", (t) => {
  const { root, primary, worktree } = repo(t);
  const outside = path.join(root, "store");
  fs.mkdirSync(outside);
  fs.writeFileSync(path.join(outside, "keep.txt"), "keep");
  start(primary, "7", "demo", "me");
  commitAndPush(worktree);
  fs.symlinkSync(outside, path.join(worktree, "node_modules"), "junction");
  fs.mkdirSync(path.join(worktree, "target", "debug"), { recursive: true });
  fs.symlinkSync(outside, path.join(worktree, "target", "debug", "linked"), "junction");
  fs.writeFileSync(path.join(worktree, "target", "debug", "app.bin"), "bin");
  mergeIntoMain(primary);

  const report = finish(primary, "7", "me");

  assert.match(report, /^worktree: removed$/m);
  assert.match(report, /^local branch feature\/issue-7-demo: deleted$/m);
  assert.match(report, /^remote branch: deleted$/m);
  assert.equal(fs.existsSync(worktree), false);
  assert.equal(fs.readFileSync(path.join(outside, "keep.txt"), "utf8"), "keep");
  assert.equal(git(primary, "branch", "--list", BRANCH), "");
  assert.equal(remoteBranch(primary), "");
});

test("finish refuses worktrees this session did not create", (t) => {
  const { primary, worktree } = repo(t);
  start(primary, "7", "demo", "someone-else");
  assert.throws(() => finish(primary, "7", "me"), /not created by this session/);
  git(primary, "worktree", "add", "-q", "-b", "feature/issue-8-manual", path.join(path.dirname(worktree), "Iqleb-issue-8"), "origin/main");
  assert.throws(() => finish(primary, "8", "me"), /not created by this session/);
  assert.throws(() => finish(primary, "9", "me"), /no worktree/);
  assert.equal(fs.existsSync(worktree), true);
  assert.equal(git(primary, "branch", "--list", BRANCH), `+ ${BRANCH}`);
});

test("finish refuses uncommitted or unpushed work even when the task was abandoned", (t) => {
  const { primary, worktree } = repo(t);
  start(primary, "7", "demo", "me");
  fs.writeFileSync(path.join(worktree, "draft.txt"), "draft");
  assert.throws(() => finish(primary, "7", "me", { abandoned: true }), /uncommitted changes/);
  git(worktree, "add", "draft.txt");
  git(worktree, "commit", "-qm", "draft");
  assert.throws(() => finish(primary, "7", "me", { abandoned: true }), /not on origin/);
  assert.equal(fs.readFileSync(path.join(worktree, "draft.txt"), "utf8"), "draft");
});

test("finish keeps unmerged work unless abandoned, and then keeps it on origin", (t) => {
  const { primary, worktree } = repo(t);
  start(primary, "7", "demo", "me");
  commitAndPush(worktree);
  assert.throws(() => finish(primary, "7", "me"), Refusal);

  const report = finish(primary, "7", "me", { abandoned: true });

  assert.match(report, /^worktree: removed$/m);
  assert.match(report, /^local branch feature\/issue-7-demo: deleted$/m);
  assert.match(report, /^remote branch: kept \(not merged\)$/m);
  assert.notEqual(remoteBranch(primary), "");
});

test("finish refuses a worktree that is no longer on the branch start created", (t) => {
  const { primary, worktree } = repo(t);
  start(primary, "7", "demo", "me");
  git(primary, "switch", "-q", "--detach");
  git(worktree, "switch", "-q", "main");
  assert.throws(() => finish(primary, "7", "me"), /not on feature\/issue-7-demo/);
  assert.notEqual(git(primary, "branch", "--list", "main"), "");
  assert.equal(fs.existsSync(worktree), true);
});

test("finish refuses while another worktree is nested inside the worktree", (t) => {
  const { primary, worktree } = repo(t);
  start(primary, "7", "demo", "me");
  const nested = path.join(worktree, ".claude", "worktrees", "other");
  git(primary, "worktree", "add", "-q", "--detach", nested, "origin/main");
  fs.writeFileSync(path.join(nested, "work.txt"), "work");
  assert.throws(() => finish(primary, "7", "me"), /another worktree inside/);
  assert.equal(fs.readFileSync(path.join(nested, "work.txt"), "utf8"), "work");
});

test("finish refuses to run from inside the worktree it would delete", (t) => {
  const { primary, worktree } = repo(t);
  start(primary, "7", "demo", "me");
  assert.throws(() => finish(path.join(worktree, "."), "7", "me"), /outside/);
  assert.equal(fs.existsSync(worktree), true);
});

test("finish leaves a locked worktree for a later retry", { skip: process.platform !== "win32" }, async (t) => {
  const { root, primary, worktree } = repo(t);
  start(primary, "7", "demo", "me");
  commitAndPush(worktree);
  mergeIntoMain(primary);
  fs.mkdirSync(path.join(worktree, "target"));
  const locked = path.join(worktree, "target", "app.exe");
  fs.writeFileSync(locked, "exe");
  const ready = path.join(root, "ready");
  const holder = spawn(
    "powershell",
    ["-NoProfile", "-Command", `$f=[IO.File]::Open('${locked}','Open','Read','None'); New-Item '${ready}' | Out-Null; Start-Sleep 60`],
    { stdio: "ignore" },
  );
  try {
    const deadline = Date.now() + 30_000;
    while (!fs.existsSync(ready) && Date.now() < deadline) await new Promise((r) => setTimeout(r, 100));
    assert.equal(fs.existsSync(ready), true);
    const report = finish(primary, "7", "me");
    assert.match(report, /^worktree: left .* rerun this command$/m);
    assert.match(report, /^remote branch: deleted$/m);
    assert.equal(fs.existsSync(locked), true);
  } finally {
    holder.kill();
    if (holder.exitCode === null && holder.signalCode === null) await new Promise((r) => holder.once("exit", r));
  }
  assert.throws(() => finish(primary, "7", "someone-else"), /no worktree/);
  assert.equal(finish(primary, "7", "me"), "worktree: removed");
  assert.equal(fs.existsSync(worktree), false);
  assert.throws(() => finish(primary, "7", "me"), /no worktree/);
});

const flagOf = (worktree) => path.join(git(worktree, "rev-parse", "--absolute-git-dir"), "iqleb-withheld");

test("start marks the worktree withheld only when asked, and finish still removes it", (t) => {
  const { primary, worktree } = repo(t);
  assert.match(start(primary, "7", "demo", "me", { withheld: true }), /on feature\/issue-7-demo \(withheld\)$/);
  assert.equal(fs.existsSync(flagOf(worktree)), true);
  assert.equal(git(worktree, "status", "--porcelain"), "");
  commitAndPush(worktree);
  mergeIntoMain(primary);
  assert.match(finish(primary, "7", "me"), /^worktree: removed$/m);
  assert.equal(fs.existsSync(worktree), false);
});

test("start without the flag leaves the worktree unmarked", (t) => {
  const { primary, worktree } = repo(t);
  assert.doesNotMatch(start(primary, "7", "demo", "me"), /withheld/);
  assert.equal(fs.existsSync(flagOf(worktree)), false);
});

test("the command line passes --withheld after the slug", (t) => {
  const { primary, worktree } = repo(t);
  const script = path.resolve(import.meta.dirname, "agent-worktree.mjs");
  const result = spawnSync("node", [script, "start", "7", "demo", "--withheld", "--owner", "me"], { cwd: primary, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
  assert.equal(result.status, 0, result.stderr);
  assert.equal(fs.existsSync(flagOf(worktree)), true);
});

test("the command line leaves the worktree unmarked without --withheld", (t) => {
  const { primary, worktree } = repo(t);
  const script = path.resolve(import.meta.dirname, "agent-worktree.mjs");
  const result = spawnSync("node", [script, "start", "7", "demo", "--owner", "me"], { cwd: primary, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
  assert.equal(result.status, 0, result.stderr);
  assert.equal(fs.existsSync(flagOf(worktree)), false);
});

function githubOrigin(primary, root) {
  git(primary, "config", `url.${path.join(root, "origin.git")}.insteadOf`, "https://github.com/someone/Iqleb.git");
  git(primary, "config", "remote.origin.url", "https://github.com/someone/Iqleb.git");
}

function fakeCli(code, text) {
  const calls = [];
  const cli = (args, { out, err }) => {
    calls.push(args);
    (code === 0 ? out : err)(text);
    return code;
  };
  return { cli, calls };
}

test("start claims the issue on origin's GitHub repository before it creates the worktree", (t) => {
  const { root, primary, worktree } = repo(t);
  githubOrigin(primary, root);
  const { cli, calls } = fakeCli(0, "REQUEST x\n#7: held by session me on feature/issue-7-demo until 2026-11-20T06:00:00Z\n");
  const report = start(primary, "7", "demo", "me", { cli });
  assert.deepEqual(calls, [["claim", "7", "--branch", BRANCH, "--session", "me", "--repo", "someone/Iqleb"]]);
  assert.equal(report, `claim: #7: held by session me on feature/issue-7-demo until 2026-11-20T06:00:00Z\n${worktree} on ${BRANCH}`);
  assert.equal(fs.existsSync(worktree), true);
});

test("start refuses an issue that is taken and creates nothing", (t) => {
  const { root, primary, worktree } = repo(t);
  githubOrigin(primary, root);
  const { cli } = fakeCli(4, "agent-issue: #7 is held by session other on feature/issue-7-x until 2026-11-20T06:00:00Z\n");
  assert.throws(() => start(primary, "7", "demo", "me", { cli }), (error) => error instanceof Refusal && error.message === "#7 is held by session other on feature/issue-7-x until 2026-11-20T06:00:00Z");
  assert.equal(fs.existsSync(worktree), false);
  assert.equal(git(primary, "branch", "--list", BRANCH), "");
});

test("start and finish still work when GitHub cannot be reached, with a warning", (t) => {
  const { root, primary, worktree } = repo(t);
  githubOrigin(primary, root);
  const { cli, calls } = fakeCli(1, "agent-issue: GET repos/someone/Iqleb/issues/7 failed: error connecting to api.github.com\n");
  const started = start(primary, "7", "demo", "me", { cli });
  assert.equal(started, `claim: warning: not synced with GitHub (GET repos/someone/Iqleb/issues/7 failed: error connecting to api.github.com)\n${worktree} on ${BRANCH}`);
  commitAndPush(worktree);
  mergeIntoMain(primary);
  const report = finish(primary, "7", "me", { cli });
  assert.match(report, /^worktree: removed$/m);
  assert.match(report, /^claim: warning: not synced with GitHub \(GET repos\/someone\/Iqleb\/issues\/7 failed: error connecting to api\.github\.com\)$/m);
  assert.deepEqual(calls[1], ["release", "7", "--session", "me", "--repo", "someone/Iqleb"]);
  assert.equal(fs.existsSync(worktree), false);
});

test("finish releases the claim after the cleanup, and a claim held elsewhere does not stop it", (t) => {
  const { root, primary, worktree } = repo(t);
  githubOrigin(primary, root);
  start(primary, "7", "demo", "me", { cli: fakeCli(0, "ok\n").cli });
  commitAndPush(worktree);
  const released = fakeCli(0, "#7: released as ready\n");
  const report = finish(primary, "7", "me", { abandoned: true, cli: released.cli });
  assert.match(report, /^claim: #7: released as ready$/m);
  assert.deepEqual(released.calls, [["release", "7", "--session", "me", "--repo", "someone/Iqleb"]]);
  start(primary, "8", "again", "me", { cli: fakeCli(0, "ok\n").cli });
  const other = path.join(root, "Iqleb-issue-8");
  git(other, "push", "-q", "-u", "origin", "feature/issue-8-again");
  const held = finish(primary, "8", "me", { abandoned: true, cli: fakeCli(4, "agent-issue: #8 is held by session other on b until 2026-11-20T06:00:00Z\n").cli });
  assert.match(held, /^worktree: removed$/m);
  assert.match(held, /^claim: warning: not synced with GitHub \(#8 is held by session other on b until 2026-11-20T06:00:00Z\)$/m);
});

test("an origin that is no GitHub repository is never claimed on, also from the command line", (t) => {
  const { primary, worktree } = repo(t);
  const cli = () => assert.fail("called the issue CLI");
  assert.equal(start(primary, "7", "demo", "me", { cli }), `claim: skipped (origin is not a GitHub repository)\n${worktree} on ${BRANCH}`);
  commitAndPush(worktree);
  assert.match(finish(primary, "7", "me", { abandoned: true, cli }), /^claim: skipped \(origin is not a GitHub repository\)$/m);
  const script = path.resolve(import.meta.dirname, "agent-worktree.mjs");
  const result = spawnSync("node", [script, "start", "8", "cli", "--owner", "me"], { cwd: primary, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.stdout, /^claim: skipped \(origin is not a GitHub repository\)\n/);
});

test("origin's repository is read from an https or ssh GitHub address", (t) => {
  const { root, primary } = repo(t);
  const seen = [];
  const cli = (args) => {
    seen.push(args.at(-1));
    return 0;
  };
  for (const [index, url] of ["https://github.com/a/b", "https://github.com/a/b.git/", "git@github.com:a/b.git", "ssh://git@github.com/a/b.c.git", "https://token@github.com/a/b"].entries()) {
    git(primary, "config", `url.${path.join(root, "origin.git")}.insteadOf`, url);
    git(primary, "config", "remote.origin.url", url);
    start(primary, String(20 + index), "x", "me", { cli });
  }
  assert.deepEqual(seen, ["a/b", "a/b", "a/b", "a/b.c", "a/b"]);
  for (const [index, url] of ["https://gitlab.com/a/b.git", "https://github.com.evil.example/a/b.git", "https://example.com/github.com/a/b", "https://github.com/a", "https://github.com/a/b/c"].entries()) {
    git(primary, "config", `url.${path.join(root, "origin.git")}.insteadOf`, url);
    git(primary, "config", "remote.origin.url", url);
    assert.match(start(primary, String(30 + index), "x", "me", { cli: () => assert.fail(url) }), /^claim: skipped \(origin is not a GitHub repository\)\n/);
  }
});

test("start and finish work when the terminal passes safe.bareRepository=explicit in GIT_CONFIG_PARAMETERS", (t) => {
  const inherited = process.env.GIT_CONFIG_PARAMETERS;
  process.env.GIT_CONFIG_PARAMETERS = "'safe.bareRepository=explicit'";
  t.after(() => (inherited === undefined ? delete process.env.GIT_CONFIG_PARAMETERS : (process.env.GIT_CONFIG_PARAMETERS = inherited)));
  const { primary, worktree } = repo(t);
  start(primary, "7", "demo", "me");
  commitAndPush(worktree);
  mergeIntoMain(primary);
  assert.match(finish(primary, "7", "me"), /^remote branch: deleted$/m);
  assert.equal(fs.existsSync(worktree), false);
});

test("a folder that a child process still uses is removed once the child ends, and a lasting error is thrown", async (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "remove-tree-"));
  t.after(() => fs.promises.rm(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));
  const held = path.join(dir, "held");
  fs.mkdirSync(held);
  const child = spawn(process.execPath, ["-e", "console.log('up'); setTimeout(() => {}, 1000)"], { cwd: held, stdio: ["ignore", "pipe", "ignore"] });
  await new Promise((resolve) => child.stdout.once("data", resolve));
  if (process.platform === "win32") assert.throws(() => removeTree(held, { retries: 0 }), ({ code }) => ["EBUSY", "EPERM"].includes(code));
  removeTree(held, { retries: 100, delayMs: 100 });
  assert.equal(fs.existsSync(held), false);
});
