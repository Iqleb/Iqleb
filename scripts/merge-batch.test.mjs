import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { cpus, tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, test } from "node:test";
import { headroom, idleCpus, main, sweepProblems, tee } from "./merge-batch.mjs";

let root;
let work;
let other;

function git(cwd, ...args) {
  const result = spawnSync("git", args, { cwd, encoding: "utf8", input: "" });
  assert.equal(result.status, 0, `git ${args.join(" ")}: ${result.stderr}`);
  return result.stdout.trim();
}

function clone(name) {
  const dir = join(root, name);
  git(root, "clone", "--quiet", join(root, "origin.git"), dir);
  for (const [key, value] of [["user.name", "t"], ["user.email", "t@example.invalid"], ["core.autocrlf", "false"]]) git(dir, "config", key, value);
  return dir;
}

function commit(dir, path, text) {
  writeFileSync(join(dir, path), text);
  git(dir, "add", path);
  git(dir, "commit", "--quiet", "--no-verify", "-m", `${path} ${text}`.trim());
  return git(dir, "rev-parse", "HEAD");
}

function pull(number, path, text) {
  git(other, "checkout", "--quiet", "-B", `pr-${number}`, "origin/main");
  const sha = commit(other, path, text);
  git(other, "push", "--quiet", "--force", "origin", `HEAD:refs/pull/${number}/head`);
  return sha;
}

function moveMain(path, text) {
  git(other, "fetch", "--quiet", "origin");
  git(other, "checkout", "--quiet", "-B", "up", "origin/main");
  commit(other, path, text);
  git(other, "push", "--quiet", "origin", "HEAD:main");
}

const gitDir = (...path) => join(work, ".git", ...path);
const record = () => gitDir(readdirSync(gitDir()).find((name) => /^iqleb-batch-.*\.json$/.test(name)));
const originMain = () => git(join(root, "origin.git"), "rev-parse", "main");
const showMain = (path) => git(join(root, "origin.git"), "show", `main:${path}`);

function deps({ status = 0, out = "=== preflight summary\nPASS  test  (1s)\n", lock = 0, pr = "open main" } = {}) {
  const printed = [];
  const ran = [];
  return {
    printed,
    ran,
    cwd: work,
    platform: "linux",
    run: async (command, args, cwd) => {
      if (args.includes("install")) return { status: 0, out: "" };
      ran.push([command, ...args]);
      if (command === "node" || command === "git") return { status: spawnSync(command, args, { cwd }).status, out: "" };
      return { status, out };
    },
    lock: () => lock,
    held: (command, args) => [command, args],
    headroom: async () => ({ diskGib: 100, memoryGib: 32 }),
    idleCpus: async () => 16,
    gh: () => ({ ok: true, out: pr }),
    print: (line) => printed.push(line),
    pause: async () => {},
  };
}

beforeEach(() => {
  root = mkdtempSync(join(tmpdir(), "merge-batch-"));
  git(root, "init", "--quiet", "--bare", "--initial-branch=main", "origin.git");
  const seed = clone("seed");
  git(seed, "checkout", "--quiet", "-B", "main");
  commit(seed, "base.txt", "base\n");
  git(seed, "push", "--quiet", "origin", "main");
  work = clone("work");
  other = clone("other");
  process.env.IQLEB_BATCH_DIR = join(root, "batch");
  process.env.CLAUDE_CODE_SESSION_ID = "test";
  process.env.IQLEB_BATCH_MIN_FREE_GIB = "0";
  for (const name of ["CODEX_SESSION_ID", "IQLEB_BATCH_SLOTS", "IQLEB_HEAVY_HELD"]) delete process.env[name];
  process.env.GIT_AUTHOR_NAME = process.env.GIT_COMMITTER_NAME = "t";
  process.env.GIT_AUTHOR_EMAIL = process.env.GIT_COMMITTER_EMAIL = "t@example.invalid";
});

afterEach(() => rmSync(root, { recursive: true, force: true, maxRetries: 5 }));

test("gate checks the merged result once and merge pushes exactly that commit", async () => {
  const heads = [`1@${pull(1, "a.txt", "a\n")}`, `2@${pull(2, "b.txt", "b\n")}`];
  const run = deps();
  assert.equal(await main(["gate", ...heads], run), 0);
  assert.equal(run.ran.length, 1);
  assert.deepEqual(run.ran[0].slice(0, 4), ["cargo", "xtask", "preflight", "--merged"]);
  assert.ok(run.ran[0].includes("--affected"));
  const checked = JSON.parse(readFileSync(record(), "utf8")).candidate;
  assert.equal(await main(["merge"], run), 0);
  assert.equal(originMain(), checked);
  assert.equal(showMain("a.txt"), "a");
  assert.equal(showMain("b.txt"), "b");
});

test("--full checks with every step before the merge", async () => {
  const run = deps();
  await main(["gate", "--full", `1@${pull(1, "a.txt", "a\n")}`], run);
  assert.ok(!run.ran[0].includes("--affected"));
});

test("a failed gate cannot be merged", async () => {
  const before = originMain();
  const run = deps({ status: 1 });
  assert.equal(await main(["gate", `1@${pull(1, "a.txt", "a\n")}`], run), 1);
  assert.equal(await main(["merge"], run), 3);
  assert.equal(originMain(), before);
});

test("a conflicting pull request drops out of the batch", async () => {
  const heads = [`1@${pull(1, "a.txt", "one\n")}`, `2@${pull(2, "a.txt", "two\n")}`];
  const run = deps();
  assert.equal(await main(["gate", ...heads], run), 0);
  assert.ok(run.printed.some((line) => line.startsWith("#2 dropped")));
  assert.equal(await main(["merge"], run), 0);
  assert.equal(showMain("a.txt"), "one");
});

test("only the reviewed commit is gated and merged", async () => {
  const reviewed = pull(1, "a.txt", "a\n");
  const run = deps();
  assert.equal(await main(["gate", `1@${reviewed}`], run), 0);
  pull(1, "a.txt", "changed\n");
  const before = originMain();
  assert.equal(await main(["merge"], run), 3);
  assert.equal(await main(["gate", `1@${reviewed}`], run), 3);
  assert.equal(originMain(), before);
});

test("main moving in other files is merged without a new gate, in the same files not", async () => {
  const run = deps();
  await main(["gate", `1@${pull(1, "a.txt", "a\n")}`], run);
  moveMain("elsewhere.txt", "x\n");
  assert.equal(await main(["merge"], run), 0);
  assert.equal(showMain("elsewhere.txt"), "x");
  assert.equal(showMain("a.txt"), "a");
  await main(["gate", `2@${pull(2, "base.txt", "base\nmore\n")}`], run);
  moveMain("base.txt", "other\n");
  const before = originMain();
  assert.equal(await main(["merge"], run), 3);
  assert.equal(originMain(), before);
});

test("nothing is pushed while another session holds the merge lock", async () => {
  await main(["gate", `1@${pull(1, "a.txt", "a\n")}`], deps());
  const before = originMain();
  const now = Date.now;
  let time = now();
  Date.now = () => (time += 10 * 60_000);
  try {
    assert.equal(await main(["merge"], deps({ lock: 4 })), 4);
  } finally {
    Date.now = now;
  }
  assert.equal(originMain(), before);
});

test("merge needs no sweep and runs none, whether one is missing or red", async () => {
  const sweeps = () => git(join(root, "origin.git"), "for-each-ref", "--format=%(refname)", "refs/verify");
  const run = deps();
  await main(["gate", `1@${pull(1, "a.txt", "a\n")}`], run);
  assert.equal(await main(["merge"], run), 0);
  assert.equal(sweeps(), "");
  assert.equal(await main(["sweep"], deps({ status: 1, out: "=== preflight summary\nFAIL  test\n" })), 1);
  const red = sweeps();
  assert.match(red, /-fail$/);
  await main(["gate", `2@${pull(2, "b.txt", "b\n")}`], run);
  const steps = run.ran.length;
  assert.equal(await main(["merge"], run), 0);
  assert.equal(run.ran.length, steps);
  assert.equal(sweeps(), red);
  assert.equal(showMain("b.txt"), "b");
});

test("a sweep with a failed, unexpected skipped or missing test step is not a pass", () => {
  const summary = (lines) => `=== preflight summary\n${lines}`;
  assert.deepEqual(sweepProblems(0, summary("PASS  test  (1s)\nSKIP  msrv  — opt-in\n")), []);
  assert.deepEqual(sweepProblems(0, summary("PASS  test  (1s)\nSKIP  gui-smoke  — no browser\n")), ["SKIP gui-smoke"]);
  assert.deepEqual(sweepProblems(1, summary("FAIL  test\n")), ["FAIL test"]);
  assert.deepEqual(sweepProblems(0, summary("PASS  fmt  (1s)\n")), ["no passing test step"]);
});

test("blame names the pull request that breaks the batch", async () => {
  const heads = [1, 2, 3].map((number) => `${number}@${pull(number, `${number}.txt`, "x\n")}`);
  const run = deps({ status: 1 });
  await main(["gate", ...heads], run);
  assert.equal(await main(["blame", "--", "node", "-e", "process.exit(require('node:fs').existsSync('2.txt') ? 1 : 0)"], run), 0);
  assert.ok(run.printed.includes("CULPRIT Merge pull request #2"));
});

test("revert takes a merged pull request out of main", async () => {
  const run = deps();
  await main(["gate", `1@${pull(1, "a.txt", "a\n")}`, `12@${pull(12, "b.txt", "b\n")}`], run);
  await main(["merge"], run);
  assert.equal(await main(["revert", "1"], run), 0);
  assert.notEqual(spawnSync("git", ["cat-file", "-e", "main:a.txt"], { cwd: join(root, "origin.git") }).status, 0);
  assert.equal(showMain("b.txt"), "b");
});

test("a closed pull request or one into another branch is refused", async () => {
  const head = `1@${pull(1, "a.txt", "a\n")}`;
  assert.equal(await main(["gate", head], deps({ pr: "open feature/x" })), 1);
  assert.equal(await main(["gate", head], deps({ pr: "closed main" })), 1);
});

test("a sweep that a host cannot complete records nothing", async () => {
  const run = deps({ out: "=== preflight summary\nPASS  test  (1s)\nSKIP  gui-smoke  — no browser\n" });
  assert.equal(await main(["sweep"], run), 1);
  assert.equal(await main(["sweep"], deps({ status: 1, out: "=== preflight summary\nFAIL  disk\n" })), 1);
  assert.equal(git(join(root, "origin.git"), "for-each-ref", "refs/verify"), "");
});

test("commands of the batch start without the service variables", async () => {
  const names = ["GH_TOKEN", "GITHUB_TOKEN", "ANTHROPIC_API_KEY", "CLAUDE_CODE_OAUTH_TOKEN", "OPENAI_API_KEY"];
  const before = names.map((name) => process.env[name]);
  for (const name of names) process.env[name] = "placeholder";
  const present = `${JSON.stringify(names)}.filter((name) => name in process.env)`;
  const seen = join(root, "seen").replaceAll("\\", "/");
  const hook = `#!/bin/sh\nprintf %s "$GH_TOKEN$GITHUB_TOKEN" >> "${seen}"\n`;
  try {
    git(work, "config", "core.hooksPath", ".githooks");
    mkdirSync(join(other, ".githooks"));
    writeFileSync(join(other, ".githooks", "post-checkout"), "", { mode: 0o755 });
    const heads = [`1@${pull(1, ".githooks/post-checkout", hook)}`, `2@${pull(2, "2.txt", "x\n")}`];
    const run = deps();
    run.run = (command, args, cwd) => (command === "git" ? tee(command, args, cwd) : tee(process.execPath, ["-e", `process.exit(${present}.length)`], cwd));
    assert.equal(await main(["gate", ...heads], run), 0, run.printed.join("\n"));
    const probe = `process.exit(${present}.length || require("node:fs").existsSync("2.txt") ? 1 : 0)`;
    assert.equal(await main(["blame", "--", process.execPath, "-e", probe], run), 0, run.printed.join("\n"));
    assert.ok(run.printed.includes("CULPRIT Merge pull request #2"), run.printed.join("\n"));
    assert.equal(await main(["merge"], run), 0, run.printed.join("\n"));
    assert.equal(await main(["revert", "2"], run), 0, run.printed.join("\n"));
    assert.equal(existsSync(seen) ? readFileSync(seen, "utf8") : "", "");
  } finally {
    names.forEach((name, at) => (before[at] === undefined ? delete process.env[name] : (process.env[name] = before[at])));
  }
});

test("merge refuses a stored record that does not rebuild into its candidate", async () => {
  const run = deps();
  await main(["gate", `1@${pull(1, "a.txt", "a\n")}`], run);
  const stored = record();
  const state = JSON.parse(readFileSync(stored, "utf8"));
  git(join(root, "batch"), "commit", "--quiet", "--no-verify", "--allow-empty", "-m", "extra");
  const extra = git(join(root, "batch"), "rev-parse", "HEAD");
  const before = originMain();
  for (const changed of [{ candidate: extra }, { heads: [{ ...state.heads[0], sha: state.heads[0].sha.slice(0, 12) }] }]) {
    writeFileSync(stored, JSON.stringify({ ...state, ...changed }));
    assert.equal(await main(["merge"], run), 3, run.printed.join("\n"));
    assert.equal(originMain(), before);
  }
  writeFileSync(stored, JSON.stringify(state));
  assert.equal(await main(["merge"], run), 0, run.printed.join("\n"));
  assert.equal(originMain(), state.candidate);
});

test("the heads are read without the shared FETCH_HEAD, which another process can overwrite", async () => {
  const sha = pull(1, "a.txt", "a\n");
  const shared = join(work, ".git", "FETCH_HEAD");
  rmSync(shared, { force: true });
  mkdirSync(shared);
  const run = deps();
  assert.equal(await main(["gate", `1@${sha}`], run), 0, run.printed.join("\n"));
  assert.equal(await main(["merge"], run), 0, run.printed.join("\n"));
  assert.equal(showMain("a.txt"), "a");
});

function held(options) {
  let free;
  let entered;
  const inside = new Promise((done) => (entered = done));
  const gone = new Promise((done) => (free = done));
  const run = deps(options);
  const real = run.run;
  run.run = async (command, args, ...rest) => {
    if (command === "cargo") {
      entered();
      await gone;
    }
    return real(command, args, ...rest);
  };
  return { run, inside, free };
}

const verifyRefs = () => git(join(root, "origin.git"), "for-each-ref", "--format=%(refname)", "refs/verify").split("\n").filter(Boolean);
const redSweep = () => deps({ status: 1, out: "=== preflight summary\nFAIL  test\n" });

async function overlappingSweeps() {
  const passing = held();
  const pass = main(["sweep"], passing.run);
  await passing.inside;
  process.env.CLAUDE_CODE_SESSION_ID = "other";
  assert.equal(await main(["sweep"], redSweep()), 1);
  passing.free();
  return { code: await pass, printed: passing.run.printed };
}

test("a passing sweep does not erase a red that another published while it ran", async () => {
  const { code, printed } = await overlappingSweeps();
  assert.equal(code, 1, printed.join("\n"));
  assert.ok(verifyRefs().includes(`refs/verify/sweep-linux/${originMain()}-fail`));
});

test("a passing sweep does not erase a red newer than the one it saw at its start", async () => {
  assert.equal(await main(["sweep"], redSweep()), 1);
  const { code, printed } = await overlappingSweeps();
  assert.equal(code, 1, printed.join("\n"));
  assert.ok(verifyRefs().includes(`refs/verify/sweep-linux/${originMain()}-fail`));
});

test("a rerun that saw the red and passes clears it", async () => {
  assert.equal(await main(["sweep"], redSweep()), 1);
  assert.equal(await main(["sweep"], redSweep()), 1);
  assert.equal(await main(["sweep"], deps()), 0);
  assert.deepEqual(verifyRefs(), [`refs/verify/sweep-linux/${originMain()}-pass`]);
});

function refuseVerifyRefs() {
  const log = join(root, "refused");
  const hook = `#!/bin/sh\necho x >> "${log.replaceAll("\\", "/")}"\necho "error: RPC failed; HTTP 403" >&2\nexit 1\n`;
  writeFileSync(join(root, "origin.git", "hooks", "pre-receive"), hook, { mode: 0o755 });
  return () => readFileSync(log, "utf8").trim().split("\n").length;
}

for (const [result, sweepDeps, problems] of [["PASS", deps, ""], ["FAIL", redSweep, "FAIL test"]]) {
  test(`a ${result} that origin refuses to record is reported once with the refusal`, async () => {
    const pushes = refuseVerifyRefs();
    const run = sweepDeps();
    assert.equal(await main(["sweep"], run), 1);
    const printed = run.printed.join("\n");
    assert.match(printed, new RegExp(`SWEEP ${result} linux ${originMain().slice(0, 10)} not recorded ${problems}`));
    assert.match(printed, /HTTP 403/);
    assert.doesNotMatch(printed, /run sweep again/);
    assert.equal(pushes(), 1);
  });
}

test("a red beside a pass of the same commit counts as red", async () => {
  const origin = join(root, "origin.git");
  for (const result of ["pass", "fail"]) git(origin, "update-ref", `refs/verify/sweep-linux/${originMain()}-${result}`, originMain());
  const run = deps();
  await main(["status"], run);
  assert.ok(run.printed.some((line) => line.startsWith("linux: fail at ")), run.printed.join("\n"));
  assert.equal(await main(["sweep"], redSweep()), 1);
});

test("a pull request closed or retargeted after its gate is not merged", async () => {
  const run = deps();
  await main(["gate", `1@${pull(1, "a.txt", "a\n")}`], run);
  const before = originMain();
  for (const view of ["closed main", "open feature/x"]) {
    run.gh = () => ({ ok: true, out: view });
    assert.equal(await main(["merge"], run), 1);
  }
  assert.equal(originMain(), before);
});

test("a gate in one session blocks neither the merge nor the revert of another", async () => {
  const one = `1@${pull(1, "a.txt", "a\n")}`;
  const two = `2@${pull(2, "b.txt", "b\n")}`;
  const ready = deps();
  assert.equal(await main(["gate", one], ready), 0);
  process.env.CLAUDE_CODE_SESSION_ID = "other";
  const busy = held();
  const running = main(["gate", two], busy.run);
  await busy.inside;
  process.env.CLAUDE_CODE_SESSION_ID = "test";
  try {
    assert.equal(await main(["merge"], ready), 0, ready.printed.join("\n"));
    assert.equal(await main(["revert", "1"], ready), 0, ready.printed.join("\n"));
  } finally {
    busy.free();
    await running;
  }
});

test("sessions without an id keep their own gate in each checkout", async () => {
  delete process.env.CLAUDE_CODE_SESSION_ID;
  delete process.env.CODEX_SESSION_ID;
  const linked = join(root, "linked");
  git(work, "worktree", "add", "--quiet", "--detach", linked);
  const first = deps();
  assert.equal(await main(["gate", `1@${pull(1, "a.txt", "a\n")}`], first), 0);
  const second = { ...deps(), cwd: linked };
  assert.equal(await main(["gate", `2@${pull(2, "b.txt", "b\n")}`], second), 0);
  assert.equal(await main(["merge"], first), 0, first.printed.join("\n"));
  assert.equal(showMain("a.txt"), "a");
});

test("a slot whose owner is not readable is not taken over", async () => {
  process.env.IQLEB_BATCH_SLOTS = "1";
  process.env.IQLEB_HEAVY_HELD = "x";
  writeFileSync(join(work, ".git", "iqleb-batch.busy"), "");
  assert.equal(await main(["gate", `1@${pull(1, "a.txt", "a\n")}`], deps()), 1);
});

test("two sessions gate at the same time in worktrees of their own", async () => {
  const first = held();
  const one = main(["gate", `1@${pull(1, "a.txt", "a\n")}`], first.run);
  await first.inside;
  process.env.CLAUDE_CODE_SESSION_ID = "other";
  const second = held();
  const two = main(["gate", `2@${pull(2, "b.txt", "b\n")}`], second.run);
  await second.inside;
  assert.ok(existsSync(join(root, "batch", "a.txt")) && !existsSync(join(root, "batch", "b.txt")));
  assert.ok(existsSync(join(root, "batch-1", "b.txt")) && !existsSync(join(root, "batch-1", "a.txt")));
  first.free();
  second.free();
  assert.deepEqual([await one, await two], [0, 0]);
  assert.ok(second.run.printed.some((line) => /^TIMING gate queued [\d.]+s, ran [\d.]+s$/.test(line)));
  assert.equal(await main(["merge"], second.run), 0);
  process.env.CLAUDE_CODE_SESSION_ID = "test";
  assert.equal(await main(["merge"], first.run), 0);
  assert.equal(showMain("a.txt"), "a");
  assert.equal(showMain("b.txt"), "b");
});

test("with every worktree in use a gate queues until one is free", async () => {
  process.env.IQLEB_BATCH_SLOTS = "1";
  const first = held();
  const one = main(["gate", `1@${pull(1, "a.txt", "a\n")}`], first.run);
  await first.inside;
  process.env.CLAUDE_CODE_SESSION_ID = "other";
  const run = deps();
  run.pause = async () => {
    first.free();
    await one;
  };
  assert.equal(await main(["gate", `2@${pull(2, "b.txt", "b\n")}`], run), 0, run.printed.join("\n"));
  assert.ok(run.printed.some((line) => /^QUEUE gate 0s: .*iqleb-batch\.busy is held by process \d+$/.test(line)));
  assert.ok(!existsSync(join(root, "batch-1")));
});

test("a second worktree needs measured disk, memory and processor headroom, or the gate stays serial", async () => {
  delete process.env.IQLEB_BATCH_MIN_FREE_GIB;
  process.env.IQLEB_HEAVY_HELD = "x";
  const enough = { diskGib: 30, memoryGib: 12, idleCpus: 8 };
  const head = `1@${pull(1, "a.txt", "a\n")}`;
  const first = held();
  const one = main(["gate", head], first.run);
  await first.inside;
  process.env.CLAUDE_CODE_SESSION_ID = "other";
  const cases = [
    [{ diskGib: 18 }, /slot 1 is not used: 18\.0 of 30 GiB of free disk/],
    [{ memoryGib: 11.9 }, /11\.9 of 12 GiB of available memory/],
    [{ idleCpus: 7 }, /7\.0 of 8 idle processors/],
    [{ diskGib: NaN }, /unknown of 30 GiB of free disk/],
    [{ memoryGib: undefined }, /unknown of 12 GiB of available memory/],
    [{ idleCpus: Infinity }, /unknown of 8 idle processors/],
  ];
  for (const [change, why] of cases) {
    const run = deps();
    const found = { ...enough, ...change };
    run.headroom = async () => found;
    assert.equal(await main(["gate", head], run), 1);
    assert.match(run.printed.join("\n"), /heavy slot could deadlock/);
    assert.match(run.printed.join("\n"), why);
    assert.ok(!existsSync(join(root, "batch-1")));
  }
  const run = deps();
  run.headroom = async () => enough;
  assert.equal(await main(["gate", head], run), 0, run.printed.join("\n"));
  assert.ok(existsSync(join(root, "batch-1")));
  first.free();
  assert.equal(await one, 0);
});

test("processors are sampled only once disk and memory allow a second worktree, and that counts as queue time", async () => {
  delete process.env.IQLEB_BATCH_MIN_FREE_GIB;
  process.env.IQLEB_HEAVY_HELD = "x";
  const head = `1@${pull(1, "a.txt", "a\n")}`;
  const first = held();
  const one = main(["gate", head], first.run);
  await first.inside;
  process.env.CLAUDE_CODE_SESSION_ID = "other";
  const now = Date.now;
  let skew = 0;
  let samples = 0;
  const probe = (diskGib, memoryGib) => {
    const run = deps();
    run.headroom = async () => ({ diskGib, memoryGib });
    run.idleCpus = async () => {
      samples++;
      skew += 5000;
      return 16;
    };
    return run;
  };
  for (const [diskGib, memoryGib] of [[18, 32], [NaN, 32], [100, 11], [100, undefined]]) {
    assert.equal(await main(["gate", head], probe(diskGib, memoryGib)), 1);
  }
  assert.equal(samples, 0);
  const run = probe(100, 32);
  Date.now = () => now() + skew;
  try {
    assert.equal(await main(["gate", head], run), 0, run.printed.join("\n"));
  } finally {
    Date.now = now;
  }
  assert.equal(samples, 1);
  assert.ok(run.printed.some((line) => Number(/^TIMING gate queued ([\d.]+)s/.exec(line)?.[1]) >= 5), run.printed.join("\n"));
  first.free();
  assert.equal(await one, 0);
});

test("processor headroom given with disk and memory is used without a sample", async () => {
  process.env.IQLEB_HEAVY_HELD = "x";
  const head = `1@${pull(1, "a.txt", "a\n")}`;
  const first = held();
  const one = main(["gate", head], first.run);
  await first.inside;
  process.env.CLAUDE_CODE_SESSION_ID = "other";
  const run = deps();
  run.idleCpus = async () => assert.fail("sampled");
  for (const [idle, code] of [[7, 1], [undefined, 1], [8, 0]]) {
    run.headroom = async () => ({ diskGib: 100, memoryGib: 32, idleCpus: idle });
    assert.equal(await main(["gate", head], run), code, run.printed.join("\n"));
  }
  assert.match(run.printed.join("\n"), /7\.0 of 8 idle processors[^]*unknown of 8 idle processors/);
  first.free();
  assert.equal(await one, 0);
});

test("the headroom of this host is measured, and a folder that does not exist yet counts on its volume", async () => {
  const found = await headroom(join(root, "missing", "tree"));
  assert.ok(found.diskGib > 0 && found.memoryGib > 0, JSON.stringify(found));
  const idle = await idleCpus();
  assert.ok(idle >= 0 && idle <= cpus().length, String(idle));
});

test("the worktree of a dead owner is recovered only when nothing of it can still run", async () => {
  process.env.IQLEB_BATCH_SLOTS = "1";
  process.env.IQLEB_HEAVY_HELD = "x";
  const head = `1@${pull(1, "a.txt", "a\n")}`;
  assert.equal(await main(["gate", head], deps()), 0);
  const locks = [gitDir("iqleb-batch.busy"), join(root, "batch.busy")];
  const gone = String(spawnSync(process.execPath, ["-e", ""]).pid);
  const leave = (state) => {
    for (const lock of locks) {
      writeFileSync(lock, gone);
      if (state) writeFileSync(`${lock}.state`, `${gone} ${state}`);
      else rmSync(`${lock}.state`, { force: true });
    }
  };
  for (const state of [null, "running"]) {
    leave(state);
    const run = deps();
    assert.equal(await main(["gate", head], run), 1);
    assert.match(run.printed.join("\n"), /ended without proving/);
  }
  leave("idle");
  mkdirSync(`${locks[0]}.reap`);
  assert.equal(await main(["gate", head], deps()), 1);
  rmSync(`${locks[0]}.reap`, { recursive: true });
  const index = gitDir("worktrees", "batch", "index.lock");
  writeFileSync(index, "");
  assert.equal(await main(["gate", head], deps()), 1);
  assert.ok(existsSync(index));
  rmSync(index);
  leave("idle");
  const run = deps();
  assert.equal(await main(["gate", head], run), 0, run.printed.join("\n"));
  assert.ok(locks.every((lock) => !existsSync(lock) && !existsSync(`${lock}.state`)));
});

test("a detached worktree that merge-batch did not make is left alone", async () => {
  const mine = join(root, "mine");
  git(work, "worktree", "add", "--quiet", "--detach", mine);
  writeFileSync(join(mine, "notes.txt"), "keep\n");
  process.env.IQLEB_BATCH_DIR = mine;
  const run = deps();
  assert.equal(await main(["gate", `1@${pull(1, "a.txt", "a\n")}`], run), 1);
  assert.match(run.printed.join("\n"), /was not made by merge-batch/);
  assert.equal(readFileSync(join(mine, "notes.txt"), "utf8"), "keep\n");
});

test("another batch folder that names a worktree in use does not share it", async () => {
  process.env.IQLEB_BATCH_SLOTS = "1";
  process.env.IQLEB_BATCH_DIR = join(root, "batch-1");
  const head = `1@${pull(1, "a.txt", "a\n")}`;
  const first = held();
  const one = main(["gate", head], first.run);
  await first.inside;
  process.env.CLAUDE_CODE_SESSION_ID = "other";
  process.env.IQLEB_BATCH_DIR = join(root, "batch");
  process.env.IQLEB_BATCH_SLOTS = "2";
  process.env.IQLEB_HEAVY_HELD = "x";
  const run = deps();
  assert.equal(await main(["gate", head], run), 1);
  assert.match(run.printed.join("\n"), /batch-1\.busy is held/);
  first.free();
  assert.equal(await one, 0);
});

test("one session and checkout uses its gate record from one process at a time", async () => {
  const head = `1@${pull(1, "a.txt", "a\n")}`;
  const first = held();
  const one = main(["gate", head], first.run);
  await first.inside;
  for (const command of [["gate", head], ["blame", "--", "node"]]) {
    const run = deps();
    assert.notEqual(await main(command, run), 0);
  }
  const run = deps();
  assert.equal(await main(["merge"], run), 1);
  assert.match(run.printed.join("\n"), /using its gate record/);
  first.free();
  assert.equal(await one, 0);
});

test("cargo of the branch starts only inside the heavy slot", async () => {
  const run = deps();
  delete run.held;
  run.run = async (command, args) => {
    run.ran.push([command, ...args]);
    return { status: 0, out: "" };
  };
  assert.equal(await main(["gate", `1@${pull(1, "a.txt", "a\n")}`], run), 0, run.printed.join("\n"));
  const check = run.ran.find((command) => command.includes("preflight"));
  assert.equal(check[0], process.execPath);
  assert.match(check[1], /watch-command\.mjs$/);
  assert.deepEqual(check.slice(2, 8), ["--hold", "--name", "merge-batch", "--", "cargo", "xtask"]);
});

test("an interrupted gate frees its worktree and leaves nothing to merge", async () => {
  process.env.IQLEB_BATCH_SLOTS = "1";
  const head = `1@${pull(1, "a.txt", "a\n")}`;
  assert.equal(await main(["gate", head], deps()), 0);
  const broken = deps();
  broken.run = async () => {
    throw new Error("cancelled");
  };
  await assert.rejects(main(["gate", head], broken), /cancelled/);
  assert.ok(!existsSync(gitDir("iqleb-batch.busy")));
  assert.equal(await main(["merge"], deps()), 3);
  assert.equal(await main(["gate", head], deps()), 0);
});

test("a fetch of main that loses the ref to another session is tried again", async () => {
  moveMain("elsewhere.txt", "x\n");
  const lock = gitDir("refs", "remotes", "origin", "main.lock");
  mkdirSync(gitDir("refs", "remotes", "origin"), { recursive: true });
  writeFileSync(lock, "");
  let retried = 0;
  const run = deps();
  run.pause = async () => {
    retried++;
    rmSync(lock, { force: true });
  };
  assert.equal(await main(["status"], run), 0, run.printed.join("\n"));
  assert.equal(retried, 1);
});

test("the commands of a gate build into the worktree of their own", async () => {
  const shared = process.env.CARGO_TARGET_DIR;
  process.env.CARGO_TARGET_DIR = join(root, "shared");
  try {
    const seen = await tee(process.execPath, ["-p", "process.env.CARGO_TARGET_DIR + ' ' + process.env.CARGO_BUILD_BUILD_DIR"], work);
    assert.equal(seen.out.trim(), `${join(work, "target")} ${join(work, "target")}`);
  } finally {
    if (shared === undefined) delete process.env.CARGO_TARGET_DIR;
    else process.env.CARGO_TARGET_DIR = shared;
  }
});
