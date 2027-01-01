#!/usr/bin/env node
import { spawn, spawnSync } from "node:child_process";
import { createHash, randomUUID } from "node:crypto";
import { existsSync, linkSync, mkdirSync, readFileSync, realpathSync, renameSync, rmdirSync, rmSync, statfsSync, writeFileSync } from "node:fs";
import { cpus, freemem } from "node:os";
import { basename, dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { main as lockCommand } from "./merge-lock.mjs";

const REPO = "Iqleb/Iqleb";
const WATCH = fileURLToPath(new URL("./watch-command.mjs", import.meta.url));
const LOCK_WAIT_MS = 15 * 60_000;
const LOCK_POLL_MS = 30_000;
const SLOT_WAIT_MS = 60 * 60_000;
const SLOT_POLL_MS = 10_000;
const DEFAULT_SLOTS = 2;
const EXTRA_SLOT_NEEDS = [
  ["diskGib", "IQLEB_BATCH_MIN_FREE_GIB", 30, "GiB of free disk"],
  ["memoryGib", "IQLEB_BATCH_MIN_MEMORY_GIB", 12, "GiB of available memory"],
  ["idleCpus", "IQLEB_BATCH_MIN_IDLE_CPUS", 8, "idle processors"],
];
const CPU_SAMPLE_MS = 1000;
const FETCH_ATTEMPTS = 5;
const PUSH_ATTEMPTS = 3;
const PUSH_REFUSED = /\b(HTTP|error:) 403\b/;
const HOST_PROBLEMS = /^(SKIP .+|FAIL (node-modules|disk))$/;
const SKIPS_A_SWEEP_MAY_HAVE = new Set(["msrv", "docs-lint", "closure-copies", "pe-imports", "independent-readers"]);
const SWEEP_REF = /^\S+\trefs\/verify\/sweep-(\w+)\/([0-9a-f]{40})-(pass|fail)$/;
const NO_TEST = "no passing test step";
const SERVICE_SECRET = /^(GH|GITHUB|COPILOT|ANTHROPIC|CLAUDE|CODEX|OPENAI|GEMINI|GOOGLE)_(\w*_)?(TOKEN|KEY|PAT|SECRET|PASSWORD)(_|$)|^ANTHROPIC_CUSTOM_HEADERS$|^AWS_BEARER_TOKEN_BEDROCK$/i;
const EXIT = { ok: 0, failed: 1, usage: 2, regate: 3, locked: 4 };
const USAGE = `usage: node scripts/merge-batch.mjs <command>
gate [--full] <pr>@<reviewed sha>...   merge the heads onto origin/main and check the result once in a pooled worktree
merge                                  push exactly the checked commits to main under the merge lock
sweep                                  run every step on the tip of main and record pass or fail for this platform
blame -- <command>...                  name the pull request of the last gate that makes <command> fail
revert <pr>                            take a merged pull request out of main again
status                                 show the last gate and the sweeps
Exit 0 done, 1 a check failed, 2 usage, 3 run gate again, 4 another session holds the merge lock.`;

class Stop extends Error {
  constructor(message, code = EXIT.failed) {
    super(message);
    this.code = code;
  }
}

const branchEnv = () => Object.fromEntries(Object.entries(process.env).filter(([name]) => !SERVICE_SECRET.test(name)));

export function tee(command, args, cwd) {
  return new Promise((done) => {
    const target = join(cwd, "target");
    const env = { ...branchEnv(), CARGO_TARGET_DIR: target, CARGO_BUILD_BUILD_DIR: target };
    const child = spawn(command, args, { cwd, env, stdio: ["ignore", "pipe", "inherit"] });
    let out = "";
    child.stdout.on("data", (chunk) => {
      process.stdout.write(chunk);
      out = (out + chunk).slice(-200_000);
    });
    child.on("error", (error) => done({ status: 1, out: `${out}\n${error.message}` }));
    child.on("close", (status) => done({ status: status ?? 1, out }));
  });
}

const ghCommand = (args) => {
  const result = spawnSync("gh", args, { encoding: "utf8", input: "" });
  return { ok: result.status === 0, out: (result.stdout ?? "").trim() };
};

const measured = (read) => {
  try {
    return read();
  } catch {
    return NaN;
  }
};

const cpuTimes = () => cpus().map(({ times }) => [times.idle, times.user + times.nice + times.sys + times.idle + times.irq]);

export async function headroom(path) {
  const diskGib = measured(() => {
    let existing = path;
    while (!existsSync(existing)) existing = dirname(existing);
    const { bavail, bsize } = statfsSync(existing);
    return (bavail * bsize) / 2 ** 30;
  });
  return { diskGib, memoryGib: measured(() => freemem() / 2 ** 30) };
}

export async function idleCpus() {
  const before = measured(cpuTimes);
  await new Promise((done) => setTimeout(done, CPU_SAMPLE_MS));
  const after = measured(cpuTimes);
  return measured(() => (after.length ? after.reduce((sum, [idle, total], index) => sum + (idle - before[index][0]) / (total - before[index][1]), 0) : NaN));
}

function lacking(found, needs) {
  return needs
    .filter(([name, variable, fallback]) => !(Number.isFinite(found[name]) && found[name] >= Number(process.env[variable] ?? fallback)))
    .map(([name, variable, fallback, unit]) => `${Number.isFinite(found[name]) ? found[name].toFixed(1) : "unknown"} of ${process.env[variable] ?? fallback} ${unit}`)
    .join(", ");
}

async function shortage(ctx, tree) {
  const found = await ctx.headroom(tree);
  return lacking(found, EXTRA_SLOT_NEEDS.slice(0, 2)) || lacking("idleCpus" in found ? found : { idleCpus: await ctx.idleCpus() }, EXTRA_SLOT_NEEDS.slice(2));
}

function context(overrides) {
  const deps = {
    cwd: process.cwd(),
    run: tee,
    held: (command, args) => [process.execPath, [WATCH, "--hold", "--name", "merge-batch", "--", command, ...args]],
    lock: lockCommand,
    headroom,
    idleCpus,
    gh: ghCommand,
    print: console.log,
    platform: process.platform === "win32" ? "windows" : process.platform === "darwin" ? "macos" : "linux",
    pause: (ms) => new Promise((done) => setTimeout(done, ms)),
    ...overrides,
  };
  const git = (args, { cwd = deps.cwd, check = true, date } = {}) => {
    const env = date ? { ...process.env, GIT_AUTHOR_DATE: date, GIT_COMMITTER_DATE: date } : process.env;
    const result = spawnSync("git", ["-c", "core.hooksPath=/dev/null", ...args], { cwd, env, encoding: "utf8", input: "", maxBuffer: 1 << 29 });
    if (check && result.status !== 0) throw new Stop(`git ${args.join(" ")}: ${result.stderr.trim()}`);
    return { ok: result.status === 0, status: result.status, out: result.stdout.trim(), error: result.stderr.trim() };
  };
  const common = resolve(deps.cwd, git(["rev-parse", "--git-common-dir"]).out);
  const standard = join(dirname(common), ".claude", "worktrees", "merge-batch");
  const tree = process.env.IQLEB_BATCH_DIR ?? standard;
  const session = process.env.CLAUDE_CODE_SESSION_ID || process.env.CODEX_SESSION_ID || "";
  const checkout = realpathSync.native(git(["rev-parse", "--show-toplevel"]).out);
  const key = createHash("sha256").update(JSON.stringify([session, checkout])).digest("hex").slice(0, 16);
  const identity = `${(session || "local").replace(/[^\w.-]/g, "_").slice(0, 40)}-${key}`;
  return { ...deps, git, common, standard, tree, key, state: join(common, `iqleb-batch-${identity}.json`) };
}

function alive(pid) {
  try {
    process.kill(pid, 0);
    return true;
  } catch (error) {
    return error.code === "EPERM";
  }
}

const contents = (path) => {
  try {
    return readFileSync(path, "utf8");
  } catch (error) {
    if (error.code === "ENOENT") return null;
    throw error;
  }
};

function dead(path) {
  const pid = Number(contents(path));
  return Number.isInteger(pid) && pid > 0 && !alive(pid);
}

function create(path, text) {
  const temp = `${path}.${process.pid}.tmp`;
  writeFileSync(temp, text);
  try {
    linkSync(temp, path);
    return true;
  } catch (error) {
    if (error.code === "EEXIST") return false;
    throw error;
  } finally {
    rmSync(temp, { force: true });
  }
}

function canonical(path) {
  let existing = resolve(path);
  const rest = [];
  while (!existsSync(existing)) {
    rest.unshift(basename(existing));
    existing = dirname(existing);
  }
  return join(realpathSync.native(existing), ...rest);
}

function claim(lock, safe) {
  const pid = String(process.pid);
  if (create(lock, pid)) return true;
  if (!dead(lock) || !safe(lock)) return false;
  const reap = `${lock}.reap`;
  try {
    mkdirSync(reap);
  } catch (error) {
    if (error.code === "EEXIST") return false;
    throw error;
  }
  try {
    if (!dead(lock) || !safe(lock)) return false;
    rmSync(lock);
    return create(lock, pid);
  } finally {
    rmdirSync(reap);
  }
}

const wasIdle = (lock) => contents(`${lock}.state`) === `${contents(lock)} idle`;

const phase = (locks, value) => {
  for (const lock of locks) writeFileSync(`${lock}.state`, `${process.pid} ${value}`);
};

function release(locks) {
  for (const lock of locks) {
    if (contents(lock) !== String(process.pid)) continue;
    rmSync(`${lock}.state`, { force: true });
    rmSync(lock, { force: true });
  }
}

function held(lock) {
  const owner = contents(lock);
  const advice = dead(lock) ? ", which ended without proving that its commands did: check that nothing runs in the worktree, then delete the lock" : "";
  return `${lock} is held by process ${owner || "unknown"}${advice}`;
}

async function claimSlot(ctx) {
  const count = Math.max(1, Math.floor(Number(process.env.IQLEB_BATCH_SLOTS)) || DEFAULT_SLOTS);
  const refused = [];
  for (let index = 0; index < count; index++) {
    const tree = canonical(index ? `${ctx.tree}-${index}` : ctx.tree);
    const lacking = index ? await shortage(ctx, tree) : "";
    if (lacking) {
      refused.push(`slot ${index} is not used: ${lacking}`);
      continue;
    }
    mkdirSync(dirname(tree), { recursive: true });
    const legacy = index === 0 || tree === canonical(ctx.standard) ? [join(ctx.common, "iqleb-batch.busy")] : [];
    const locks = [];
    for (const lock of [...legacy, `${tree}.busy`]) {
      if (!claim(lock, wasIdle)) {
        refused.push(held(lock));
        release(locks);
        locks.length = 0;
        break;
      }
      locks.push(lock);
      phase([lock], "idle");
    }
    if (locks.length) return { slot: { tree, locks }, refused };
  }
  return { refused };
}

async function pooled(ctx, label, work) {
  const queuedAt = Date.now();
  let slot;
  while (!slot) {
    const found = await claimSlot(ctx);
    slot = found.slot;
    if (slot) break;
    const why = found.refused.join("; ");
    if (process.env.IQLEB_HEAVY_HELD) throw new Stop(`no batch worktree is free, and waiting while holding the heavy slot could deadlock: ${why}`);
    if (Date.now() - queuedAt >= SLOT_WAIT_MS) throw new Stop(`no batch worktree became free: ${why}`);
    ctx.print(`QUEUE ${label} ${Math.round((Date.now() - queuedAt) / 1000)}s: ${why}`);
    await ctx.pause(SLOT_POLL_MS);
  }
  const startedAt = Date.now();
  const queued = (startedAt - queuedAt) / 1000;
  const ran = () => (Date.now() - startedAt) / 1000;
  const during = async (step) => {
    phase(slot.locks, "running");
    const result = await step();
    phase(slot.locks, "idle");
    return result;
  };
  const run = (command, args) => during(() => ctx.run(command, args, slot.tree));
  const heavy = (command, args) => run(...ctx.held(command, args));
  try {
    return await work({ tree: slot.tree, during, run, heavy, queued, ran });
  } finally {
    release(slot.locks);
    ctx.print(`TIMING ${label} queued ${queued.toFixed(1)}s, ran ${ran().toFixed(1)}s`);
  }
}

async function recorded(ctx, work) {
  const lock = `${ctx.state}.lock`;
  if (!claim(lock, () => true)) throw new Stop(`another process of this session and checkout is using its gate record: ${held(lock)}`);
  try {
    return await work();
  } finally {
    release([lock]);
  }
}

async function fetchMain(ctx) {
  for (let attempt = 1; ; attempt++) {
    const fetched = ctx.git(["fetch", "--quiet", "--no-write-fetch-head", "origin", "main"], { check: false });
    if (fetched.ok) return ctx.git(["rev-parse", "origin/main"]).out;
    if (attempt >= FETCH_ATTEMPTS) throw new Stop(`git fetch origin main: ${fetched.error}`);
    await ctx.pause(1000);
  }
}

function reset(ctx, slot, commit) {
  const at = { cwd: slot.tree };
  const marker = () => resolve(slot.tree, ctx.git(["rev-parse", "--git-path", "iqleb-batch"], at).out);
  if (!existsSync(join(slot.tree, ".git"))) {
    ctx.git(["worktree", "add", "--force", "--detach", slot.tree, commit]);
    writeFileSync(marker(), "");
  }
  const common = canonical(resolve(slot.tree, ctx.git(["rev-parse", "--git-common-dir"], at).out));
  if (ctx.git(["symbolic-ref", "-q", "HEAD"], { ...at, check: false }).ok) throw new Stop(`${slot.tree} is on a branch: the batch worktree must be a detached one of its own`);
  if (common !== canonical(ctx.common) || (slot.tree !== canonical(ctx.standard) && !existsSync(marker()))) throw new Stop(`${slot.tree} was not made by merge-batch for this repository: name another folder or remove it`);
  writeFileSync(marker(), "");
  ctx.git(["merge", "--abort"], { ...at, check: false });
  ctx.git(["bisect", "reset"], { ...at, check: false });
  ctx.git(["checkout", "--quiet", "--detach", "--force", commit], at);
  ctx.git(["reset", "--quiet", "--hard", commit], at);
  ctx.git(["clean", "--quiet", "-fd"], at);
}

async function install(slot) {
  const pnpm = ["install", "--frozen-lockfile"];
  const [command, args] = process.platform === "win32" ? ["cmd", ["/c", "pnpm", ...pnpm]] : ["pnpm", pnpm];
  if ((await slot.run(command, args)).status !== 0) throw new Stop("pnpm install failed in the batch worktree");
}

function mergeTree(ctx, current, other, base) {
  const args = ["--attr-source", current, "merge-tree", "--write-tree", ...(base ? [`--merge-base=${base}`] : []), current, other];
  const result = ctx.git(args, { check: false });
  if (result.status !== 0 && result.status !== 1) throw new Stop(`git ${args.join(" ")}: ${result.error}`);
  return result.ok ? result.out.split("\n")[0] : null;
}

function stack(ctx, base, heads) {
  let candidate = base;
  const merged = [];
  const dropped = [];
  for (const head of heads) {
    const tree = mergeTree(ctx, candidate, head.sha);
    if (!tree) {
      dropped.push(head);
      continue;
    }
    const message = `Merge pull request #${head.pr}\n\nReviewed commit ${head.sha}, merged by scripts/merge-batch.mjs.`;
    const date = ctx.git(["log", "-1", "--format=%cI", candidate, head.sha]).out;
    candidate = ctx.git(["-c", "commit.gpgsign=false", "commit-tree", tree, "-p", candidate, "-p", head.sha, "-m", message], { date }).out;
    merged.push(head);
  }
  return { merged, dropped, candidate };
}

function openIntoMain(ctx, pr) {
  const view = ctx.gh(["api", `repos/${REPO}/pulls/${pr}`, "-q", ".state + \" \" + .base.ref"]);
  if (view.out !== "open main") throw new Stop(`#${pr} is not an open pull request into main (${view.out || "gh could not read it"})`);
}

function reviewed(ctx, text) {
  const [, pr, sha] = /^(\d+)@([0-9a-f]{7,40})$/.exec(text) ?? [];
  if (!pr) throw new Stop(`not <pr>@<reviewed sha>: ${text}`, EXIT.usage);
  openIntoMain(ctx, pr);
  return { pr: Number(pr), sha: headOf(ctx, pr, sha) };
}

function headOf(ctx, pr, expected) {
  const ref = `refs/iqleb/batch/${ctx.key}/${pr}`;
  ctx.git(["fetch", "--quiet", "--no-write-fetch-head", "origin", `+pull/${pr}/head:${ref}`]);
  const actual = ctx.git(["rev-parse", ref]).out;
  if (!actual.startsWith(expected)) throw new Stop(`#${pr} is at ${actual}, not at the reviewed ${expected}: review the new commits, then run gate again`, EXIT.regate);
  return actual;
}

async function gate(ctx, args) {
  const full = args.includes("--full");
  const wanted = args.filter((arg) => arg !== "--full");
  if (!wanted.length) throw new Stop(USAGE, EXIT.usage);
  return recorded(ctx, () => pooled(ctx, "gate", async (slot) => {
    rmSync(ctx.state, { force: true });
    const base = await fetchMain(ctx);
    const { merged, dropped, candidate } = stack(ctx, base, wanted.map((text) => reviewed(ctx, text)));
    for (const { pr } of dropped) ctx.print(`#${pr} dropped: it conflicts with main or with an earlier pull request of this batch`);
    if (!merged.length) throw new Stop("nothing left to check");
    await slot.during(() => reset(ctx, slot, candidate));
    await install(slot);
    const check = ["xtask", "preflight", "--merged", "--base", base, ...(full ? [] : ["--affected"])];
    const { status } = await slot.heavy("cargo", check);
    const pass = status === 0;
    const record = { base, candidate, heads: merged, full, pass, queuedSeconds: slot.queued, ranSeconds: slot.ran() };
    writeFileSync(`${ctx.state}.tmp`, JSON.stringify(record, null, 1));
    renameSync(`${ctx.state}.tmp`, ctx.state);
    const numbers = merged.map(({ pr }) => `#${pr}`).join(" ");
    ctx.print(`GATE ${pass ? "PASS" : "FAIL"} ${numbers} on ${base.slice(0, 10)}, checked commit ${candidate.slice(0, 10)}`);
    return pass ? EXIT.ok : EXIT.failed;
  }));
}

function sweeps(ctx, main) {
  return ctx
    .git(["ls-remote", "origin", "refs/verify/*"])
    .out.split("\n")
    .flatMap((line) => {
      const [, platform, sha, result] = SWEEP_REF.exec(line) ?? [];
      if (!platform || !ctx.git(["merge-base", "--is-ancestor", sha, main], { check: false }).ok) return [];
      const behind = Number(ctx.git(["rev-list", "--first-parent", "--count", `${sha}..${main}`]).out);
      return [{ platform, sha, result, behind }];
    })
    .sort((left, right) => left.behind - right.behind || left.result.localeCompare(right.result));
}

function newest(all) {
  return [...new Set(all.map((sweep) => sweep.platform))].map((platform) => all.find((sweep) => sweep.platform === platform));
}

async function locked(ctx, work) {
  const quiet = () => {};
  const askedAt = Date.now();
  const deadline = askedAt + LOCK_WAIT_MS;
  let code = ctx.lock(["take", "--minutes", "16"], { print: quiet });
  while (code === EXIT.locked && Date.now() < deadline) {
    await ctx.pause(LOCK_POLL_MS);
    code = ctx.lock(["take", "--minutes", "16"], { print: quiet });
  }
  try {
    if (code !== EXIT.ok) throw new Stop("the merge lock is not ours: merge by hand or try later", code === EXIT.locked ? EXIT.locked : EXIT.failed);
    ctx.print(`TIMING merge-lock queued ${((Date.now() - askedAt) / 1000).toFixed(1)}s`);
    return await work();
  } finally {
    ctx.lock(["release"], { print: quiet });
  }
}

const names = (ctx, from, to) => ctx.git(["diff", "--name-only", "--no-renames", from, to]).out.split("\n").filter(Boolean);

const merge = (ctx) => recorded(ctx, () => push(ctx));

async function push(ctx) {
  if (!existsSync(ctx.state)) throw new Stop("no gate to merge", EXIT.regate);
  const state = JSON.parse(readFileSync(ctx.state, "utf8"));
  if (!state.pass) throw new Stop("the last gate failed", EXIT.regate);
  return locked(ctx, async () => {
    for (let attempt = 0; attempt < PUSH_ATTEMPTS; attempt++) {
      const main = await fetchMain(ctx);
      for (const { pr } of state.heads) openIntoMain(ctx, pr);
      const moved = state.heads.filter((head) => headOf(ctx, head.pr, head.sha) !== head.sha);
      const checked = stack(ctx, state.base, state.heads);
      if (moved.length || checked.dropped.length || checked.candidate !== state.candidate) throw new Stop("the stored gate does not rebuild into its checked commit: run gate again", EXIT.regate);
      let candidate = checked.candidate;
      if (main !== state.base) {
        const batch = new Set(names(ctx, state.base, candidate));
        const shared = names(ctx, state.base, main).filter((path) => batch.has(path));
        if (shared.length) throw new Stop(`main changed files of this batch (${shared.slice(0, 5).join(", ")}): run gate again`, EXIT.regate);
        const rebuilt = stack(ctx, main, state.heads);
        if (rebuilt.dropped.length) throw new Stop("main moved and the batch no longer merges: run gate again", EXIT.regate);
        candidate = rebuilt.candidate;
      }
      if (!ctx.git(["push", "--quiet", "origin", `${candidate}:refs/heads/main`], { check: false }).ok) continue;
      rmSync(ctx.state, { force: true });
      report(ctx, state, main, candidate);
      return EXIT.ok;
    }
    throw new Stop("the push to main was refused every time: run gate again", EXIT.regate);
  });
}

function report(ctx, state, main, candidate) {
  const numbers = state.heads.map(({ pr }) => `#${pr}`).join(" ");
  const moved = main === state.base ? "" : ` \`main\` had moved to \`${main}\` without touching a file of the batch.`;
  const how = state.full ? "the full preflight" : "`preflight --merged --affected`";
  const body = `Merged in the batch ${numbers} as \`${candidate}\`. Checked on \`${state.candidate}\` (base \`${state.base}\`) with ${how}.${moved}`;
  for (const { pr } of state.heads) {
    if (!ctx.gh(["api", `repos/${REPO}/issues/${pr}/comments`, "-f", `body=${body}`]).ok) ctx.print(`could not comment on #${pr}: ${body}`);
  }
  ctx.print(`MERGED ${numbers} at ${candidate.slice(0, 10)}`);
}

export function sweepProblems(status, out) {
  const summary = out.slice(Math.max(0, out.lastIndexOf("=== preflight summary")));
  const steps = [...summary.matchAll(/^(FAIL|SKIP) {2}(\S+)/gm)];
  const problems = steps.filter(([, kind, step]) => kind === "FAIL" || !SKIPS_A_SWEEP_MAY_HAVE.has(step)).map(([, kind, step]) => `${kind} ${step}`);
  if (status !== 0 && !problems.length) problems.push(`preflight exit ${status}`);
  if (!/^PASS {2}test /m.test(summary) && !problems.some((problem) => problem.endsWith(" test"))) problems.push(NO_TEST);
  return problems;
}

const remoteRef = (ctx, ref) => ctx.git(["ls-remote", "origin", ref]).out.split("\t")[0];

function publish(ctx, main, seenRed, failed) {
  const ref = `refs/verify/sweep-${ctx.platform}/${main}`;
  const [pass, fail] = [`${ref}-pass`, `${ref}-fail`];
  let error = "";
  for (let attempt = 0; attempt < PUSH_ATTEMPTS; attempt++) {
    const red = remoteRef(ctx, fail);
    let update;
    if (failed) {
      const fetched = red ? ctx.git(["fetch", "--quiet", "--no-write-fetch-head", "origin", fail], { check: false }) : { ok: true };
      if (!fetched.ok) {
        error = fetched.error;
        continue;
      }
      const mark = ctx.git(["-c", "commit.gpgsign=false", "commit-tree", `${main}^{tree}`, "-p", red || main, "-m", `Red ${ctx.platform} sweep ${randomUUID()}`]).out;
      update = ["origin", ...(remoteRef(ctx, pass) ? [`:${pass}`] : []), `${mark}:${fail}`];
    } else {
      if (red && red !== seenRed) return false;
      update = [...(red ? [`--force-with-lease=${fail}:${red}`] : []), "origin", ...(red ? [`:${fail}`] : []), `${main}:${pass}`];
    }
    const pushed = ctx.git(["push", "--quiet", "--atomic", ...update], { check: false });
    if (pushed.ok) return failed || !remoteRef(ctx, fail);
    error = pushed.error;
    if (PUSH_REFUSED.test(error)) throw new Stop(`origin refuses refs/verify from here, and a rerun would not change that:\n${error}`);
  }
  throw new Stop(`the ${failed ? "red" : "pass"} of ${main.slice(0, 10)} could not be recorded: run sweep again\n${error}`);
}

async function sweep(ctx) {
  return pooled(ctx, "sweep", async (slot) => {
    const main = await fetchMain(ctx);
    const earlier = sweeps(ctx, main).find((done) => done.platform === ctx.platform && done.sha === main);
    if (earlier?.result === "pass") {
      ctx.print(`SWEEP PASS ${main.slice(0, 10)} is recorded already`);
      return EXIT.ok;
    }
    const seenRed = remoteRef(ctx, `refs/verify/sweep-${ctx.platform}/${main}-fail`);
    await slot.during(() => reset(ctx, slot, main));
    await install(slot);
    const { status, out } = await slot.heavy("cargo", ["xtask", "preflight", "--profile", "full", "--all-steps"]);
    const problems = sweepProblems(status, out);
    const causes = problems.filter((problem) => problem !== NO_TEST);
    if (causes.length && causes.every((problem) => HOST_PROBLEMS.test(problem))) {
      ctx.print(`SWEEP INCOMPLETE ${ctx.platform} ${main.slice(0, 10)}, nothing recorded, this host cannot run: ${problems.join(", ")}`);
      return EXIT.failed;
    }
    const failed = problems.length > 0;
    let recordedNow;
    try {
      recordedNow = publish(ctx, main, seenRed, failed);
    } catch (error) {
      ctx.print(`SWEEP ${failed ? "FAIL" : "PASS"} ${ctx.platform} ${main.slice(0, 10)} not recorded ${problems.join(", ")}`);
      throw error;
    }
    if (!recordedNow) {
      ctx.print(`SWEEP FAIL ${ctx.platform} ${main.slice(0, 10)} a red recorded while this sweep ran stands: run sweep again`);
      return EXIT.failed;
    }
    ctx.print(`SWEEP ${failed ? "FAIL" : "PASS"} ${ctx.platform} ${main.slice(0, 10)} ${problems.join(", ")}`);
    return failed ? EXIT.failed : EXIT.ok;
  });
}

async function blame(ctx, args) {
  const command = args[0] === "--" ? args.slice(1) : args;
  if (!command.length || !existsSync(ctx.state)) throw new Stop("blame needs a command and a finished gate", EXIT.usage);
  return recorded(ctx, () => pooled(ctx, "blame", async (slot) => {
    const { base, candidate } = JSON.parse(readFileSync(ctx.state, "utf8"));
    await slot.during(() => reset(ctx, slot, base));
    await install(slot);
    const at = { cwd: slot.tree };
    if ((await slot.heavy(command[0], command.slice(1))).status !== 0) {
      ctx.print("the command fails on main without the batch: no pull request of it is to blame");
      return EXIT.failed;
    }
    await slot.during(() => ctx.git(["bisect", "start", "--first-parent", candidate, base], at));
    const found = await slot.heavy("git", ["bisect", "run", ...command]);
    const bad = found.status === 0 && ctx.git(["rev-parse", "refs/bisect/bad"], at).out;
    await slot.during(() => ctx.git(["bisect", "reset"], at));
    if (!bad) throw new Stop(`bisect found nothing: ${found.out.slice(-500)}`);
    ctx.print(`CULPRIT ${ctx.git(["log", "-1", "--format=%s", bad]).out}`);
    return EXIT.ok;
  }));
}

async function revert(ctx, [pr]) {
  if (!/^\d+$/.test(pr ?? "")) throw new Stop(USAGE, EXIT.usage);
  return locked(ctx, async () => {
    const main = await fetchMain(ctx);
    const commit = ctx.git(["log", "--first-parent", "--merges", "-1", "--format=%H", `--grep=^Merge pull request #${pr}\\( \\|$\\)`, main]).out;
    if (!commit) throw new Stop(`no merge of #${pr} on main`);
    const tree = mergeTree(ctx, main, `${commit}^1`, commit);
    if (!tree) throw new Stop(`the revert of #${pr} conflicts with later work: revert that first, or fix forward`);
    const [subject, parents] = ctx.git(["log", "-1", "--format=%s%n%P", commit]).out.split("\n");
    const message = `Revert "${subject}"\n\nThis reverts commit ${commit}, reversing\nchanges made to ${parents.split(" ")[0]}.`;
    const reverted = ctx.git(["-c", "commit.gpgsign=false", "commit-tree", tree, "-p", main, "-m", message]).out;
    ctx.git(["push", "--quiet", "origin", `${reverted}:refs/heads/main`]);
    ctx.print(`REVERTED #${pr} as ${reverted.slice(0, 10)}`);
    return EXIT.ok;
  });
}

async function status(ctx) {
  const main = await fetchMain(ctx);
  ctx.print(existsSync(ctx.state) ? readFileSync(ctx.state, "utf8") : "no gate waits for a merge");
  for (const found of newest(sweeps(ctx, main))) ctx.print(`${found.platform}: ${found.result} at ${found.sha.slice(0, 10)}, ${found.behind} merges ago`);
  return EXIT.ok;
}

export async function main([name, ...args], overrides = {}) {
  const command = { gate, merge, sweep, blame, revert, status }[name];
  const print = overrides.print ?? console.log;
  if (!command) {
    print(USAGE);
    return EXIT.usage;
  }
  try {
    return await command(context(overrides), args);
  } catch (error) {
    if (!(error instanceof Stop)) throw error;
    print(error.message);
    return error.code;
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  process.exitCode = await main(process.argv.slice(2));
}
