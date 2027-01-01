import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { parseArgs } from "node:util";
import { fileURLToPath, pathToFileURL } from "node:url";

const USAGE = `usage: node scripts/fork-merge-check.mjs --fork <clone> [--prs 7,8,12 | --prs-file <json>] [options]

Merges the open fork PR heads, in PR-number order, into a scratch branch
created from --base in a temporary worktree, runs the fork tests on the result
and prints FORK MERGE CHECK: pass|fail <merged head> <n> PRs <m> tests.
Pushes nothing, changes no branch or file of the clone, and removes the scratch
branch, worktree and fetched refs on exit, also on failure. Exits 1 on a
conflict or failing tests, 2 on bad input.

  --fork <path>         clone of the fork (required)
  --base <ref>          branch the scratch branch starts from (default iqleb-orc09)
  --prs <n,n,...>       PR numbers to merge instead of the default list
  --prs-file <file>     JSON array of PR numbers
                        with neither, every refs/pull/<n>/head that "git ls-remote" lists on
                        --remote is merged, except heads already contained in --base (a closed
                        PR that was never merged is listed too: name the open ones with --prs)
  --remote <name>       remote that serves refs/pull/<n>/head when it is not local (default origin)
  --test-cmd <command>  run with "sh -c" in the worktree (default: cargo test --all-targets --no-fail-fast)
  --expected <file>     JSON {"expectedFailures": [names]} (default: fork-merge-check.json beside this script)
  --timeout <sec>       limit for every git and test command (default 1800)`;

const DEFAULT_BASE = "iqleb-orc09";
const DEFAULT_TEST_CMD = "cargo test --all-targets --no-fail-fast";
const DEFAULT_TIMEOUT_SEC = 1800;
const CONFIG = path.join(path.dirname(fileURLToPath(import.meta.url)), "fork-merge-check.json");
const IDENTITY = ["-c", "user.name=fork-merge-check", "-c", "user.email=fork-merge-check@invalid", "-c", "commit.gpgsign=false"];

export function run(command, args, { cwd, timeoutMs, platform = process.platform }) {
  return new Promise((resolve) => {
    const child = spawn(command, args, { cwd, detached: platform !== "win32", stdio: ["ignore", "pipe", "pipe"] });
    const out = [];
    let timedOut = false;
    child.stdout.on("data", (chunk) => out.push(chunk));
    child.stderr.on("data", (chunk) => out.push(chunk));
    const timer = setTimeout(() => {
      timedOut = true;
      try {
        if (platform === "win32") child.kill("SIGKILL");
        else process.kill(-child.pid, "SIGKILL");
      } catch {}
    }, timeoutMs);
    child.on("error", (error) => {
      clearTimeout(timer);
      resolve({ status: 127, output: String(error.message), timedOut });
    });
    child.on("close", (status) => {
      clearTimeout(timer);
      resolve({ status: status ?? 1, output: Buffer.concat(out).toString("utf8"), timedOut });
    });
  });
}

const key = (name) => name.replaceAll("-", "_");
const sameTarget = (a, b) => key(a) === key(b);

export function parseTestOutput(output) {
  const failed = [];
  const closed = new Set();
  let target = "";
  for (const line of output.split(/\r?\n/)) {
    const running = /^\s*Running (unittests )?(\S+)(?: \((.+)\))?/.exec(line);
    if (running) target = (!(running[1] && /\blib\.rs$/.test(running[2])) && /([^\\/]+)-[0-9a-f]+(?:\.exe)?$/.exec(running[3] ?? "")?.[1]) || path.basename(running[2]).replace(/\.rs$/, "");
    const doc = /^\s*Doc-tests (\S+)/.exec(line);
    if (doc) target = `doc-tests ${doc[1]}`;
    const test = /^test (.+?)(?: - should panic)? \.\.\. FAILED$/.exec(line);
    if (test) failed.push({ name: test[1], target });
    if (line.startsWith("test result: ")) closed.add(key(target));
  }
  const named = failed.filter((entry) => closed.has(key(entry.target))).length;
  const reported = (name) => closed.has(key(name)) && failed.some((entry) => sameTarget(entry.target, name));
  for (const [, name = "lib", crashed] of output.matchAll(/^\s*error: test failed, to rerun pass `.*--(?:(?:test|bin|bench|example) (\S+)|lib)`(\s+Caused by:)?/gm)) {
    if (crashed || !reported(name)) failed.push({ name, target: name });
  }
  for (const [, pkg, crashed] of output.matchAll(/^\s*error: doctest failed, to rerun pass `(?:-p (\S+) )?--doc`(\s+Caused by:)?/gm)) {
    const name = `doc-tests ${pkg ?? /^\s*Doc-tests (\S+)/m.exec(output)?.[1]}`;
    if (crashed || !reported(name)) failed.push({ name, target: name });
  }
  let total = 0;
  let counted = 0;
  for (const [, passed, failures] of output.matchAll(/^test result: \w+\. (\d+) passed; (\d+) failed/gm)) {
    total += Number(passed) + Number(failures);
    counted += Number(failures);
  }
  const unnamed = counted - named;
  if (unnamed > 0) failed.push({ name: `${unnamed} failure${unnamed === 1 ? "" : "s"} that no test line names`, target: "" });
  return { failed, total };
}

export function judge(result, expected) {
  const { failed, total } = parseTestOutput(result.output);
  const known = (entry) => expected.some((name) => sameTarget(entry.target, name) || entry.name.split("::").includes(name));
  const unexpected = failed.filter((entry) => !known(entry)).map((entry) => entry.name);
  const broken = result.status !== 0 && failed.length === 0;
  return { pass: !result.timedOut && (result.status === 0 || (!broken && unexpected.length === 0)), unexpected, broken, total, timedOut: result.timedOut };
}

export function parsePrHeads(text) {
  const numbers = [...text.matchAll(/^[0-9a-f]+\trefs\/pull\/(\d+)\/head$/gm)].map((match) => Number(match[1]));
  return [...new Set(numbers)].sort((a, b) => a - b);
}

export function parsePrList(text) {
  const numbers = text.split(",").map((part) => part.trim()).filter(Boolean).map(Number);
  if (numbers.length === 0 || numbers.some((n) => !Number.isInteger(n) || n <= 0)) throw new Error(`invalid PR list: ${text}`);
  return [...new Set(numbers)].sort((a, b) => a - b);
}

export async function forkMergeCheck(options, runner = run, log = (line) => process.stdout.write(`${line}\n`)) {
  const { fork, base, prs: requested, remote, testCmd, expected, timeoutMs } = options;
  const git = async (args, cwd = fork) => runner("git", [...IDENTITY, ...args], { cwd, timeoutMs });
  const must = async (args, cwd) => {
    const result = await git(args, cwd);
    if (result.status !== 0) throw new Error(`git ${args.join(" ")} failed: ${result.output.trim()}`);
    return result.output.trim();
  };
  const runId = `${process.pid}-${Date.now()}`;
  const refFor = (n) => `refs/fork-merge-check/${runId}/${n}`;
  const branch = `fork-merge-check/${runId}`;
  const worktree = path.join(os.tmpdir(), `fork-merge-check-${runId}`);
  let worktreeAdded = false;
  const fetched = [];
  try {
    const baseSha = await must(["rev-parse", "--verify", "--quiet", `${base}^{commit}`]).catch(() => must(["rev-parse", "--verify", "--quiet", `${remote}/${base}^{commit}`]));
    const prs = requested ? [...requested] : parsePrHeads(await must(["ls-remote", "--refs", remote, "refs/pull/*/head"]));
    const heads = new Map();
    for (const n of prs) {
      const ref = refFor(n);
      const local = await git(["rev-parse", "--verify", "--quiet", `refs/pull/${n}/head^{commit}`]);
      if (local.status === 0) await must(["update-ref", ref, local.output.trim()]);
      else await must(["fetch", "--quiet", "--no-tags", remote, `refs/pull/${n}/head:${ref}`]);
      fetched.push(ref);
      heads.set(n, await must(["rev-parse", ref]));
    }
    if (!requested) {
      for (const n of [...prs]) {
        if ((await git(["merge-base", "--is-ancestor", heads.get(n), baseSha])).status !== 0) continue;
        log(`SKIP #${n}: already in ${base}`);
        prs.splice(prs.indexOf(n), 1);
      }
    }
    const conflictsOf = async (ours, theirs) => {
      const result = await git(["merge-tree", "--write-tree", "--name-only", ours, theirs]);
      if (result.status === 0) return [];
      if (result.status !== 1) throw new Error(`git merge-tree failed: ${result.output.trim()}`);
      const lines = result.output.split(/\r?\n/).slice(1);
      const end = lines.indexOf("");
      return lines.slice(0, end === -1 ? lines.length : end);
    };

    for (const n of prs) {
      const files = await conflictsOf(baseSha, heads.get(n));
      if (files.length) log(`CONFLICT #${n} with ${base}: ${files.join(", ")}`);
    }

    await must(["worktree", "add", "-b", branch, worktree, baseSha]);
    worktreeAdded = true;
    const inWorktree = (args) => must(args, worktree);
    const prefixes = [baseSha];
    const merged = [];
    for (const n of prs) {
      const result = await git(["merge", "--no-ff", "--no-edit", "-m", `fork-merge-check: merge #${n}`, heads.get(n)], worktree);
      if (result.status !== 0) {
        const files = (await git(["diff", "--name-only", "--diff-filter=U"], worktree)).output.split(/\r?\n/).filter(Boolean);
        log(`CONFLICT #${n} with the merge of ${merged.length ? merged.map((m) => `#${m}`).join(" ") : base}: ${files.join(", ")}`);
        for (const earlier of merged) {
          const pair = await conflictsOf(heads.get(earlier), heads.get(n));
          if (pair.length) log(`CONFLICT PAIR #${earlier} #${n}: ${pair.join(", ")}`);
        }
        log(`FORK MERGE CHECK: fail ${merged.length ? prefixes[prefixes.length - 1] : baseSha} ${merged.length} PRs 0 tests`);
        return { exitCode: 1 };
      }
      merged.push(n);
      prefixes.push(await inWorktree(["rev-parse", "HEAD"]));
    }

    const testAt = async (index) => {
      await inWorktree(["checkout", "--quiet", "--detach", prefixes[index]]);
      return judge(await runner("sh", ["-c", testCmd], { cwd: worktree, timeoutMs }), expected);
    };
    const head = prefixes[prefixes.length - 1];
    const tree = await inWorktree(["rev-parse", `${head}^{tree}`]);
    const verdict = await testAt(prefixes.length - 1);
    log(`merged tree ${tree}`);
    if (!verdict.pass) {
      const label = verdict.timedOut ? "timed out" : verdict.broken ? "the test run did not complete" : `failed: ${verdict.unexpected.join(", ")}`;
      log(`TESTS ${label}`);
      if (prefixes.length > 1 && (await testAt(0)).pass) {
        let lo = 0;
        let hi = prefixes.length - 1;
        while (hi - lo > 1) {
          const mid = (lo + hi) >> 1;
          if ((await testAt(mid)).pass) lo = mid;
          else hi = mid;
        }
        log(`FIRST BAD PREFIX #${merged[hi - 1]} (merged ${merged.slice(0, hi).map((m) => `#${m}`).join(" ")})`);
      }
    }
    log(`FORK MERGE CHECK: ${verdict.pass ? "pass" : "fail"} ${head} ${prs.length} PRs ${verdict.total} tests`);
    return { exitCode: verdict.pass ? 0 : 1 };
  } finally {
    if (worktreeAdded) await git(["worktree", "remove", "--force", worktree]);
    await git(["worktree", "prune"]);
    if (worktreeAdded) await git(["branch", "-D", branch]);
    for (const ref of fetched) await git(["update-ref", "-d", ref]);
  }
}

function fail(message) {
  process.stderr.write(`${message}\n${USAGE}\n`);
  process.exit(2);
}

async function main(argv) {
  if (argv.includes("--help")) {
    process.stdout.write(`${USAGE}\n`);
    return 0;
  }
  let values;
  try {
    ({ values } = parseArgs({
      args: argv,
      options: {
        fork: { type: "string" },
        base: { type: "string", default: DEFAULT_BASE },
        prs: { type: "string" },
        "prs-file": { type: "string" },
        remote: { type: "string", default: "origin" },
        "test-cmd": { type: "string", default: DEFAULT_TEST_CMD },
        expected: { type: "string", default: CONFIG },
        timeout: { type: "string", default: String(DEFAULT_TIMEOUT_SEC) },
      },
      strict: true,
    }));
  } catch (error) {
    fail(error.message);
  }
  if (!values.fork || !fs.existsSync(path.join(values.fork, ".git"))) fail("--fork must be a git clone");
  if (values.prs && values["prs-file"]) fail("give at most one of --prs and --prs-file");
  const timeout = Number(values.timeout);
  if (!(timeout > 0)) fail("--timeout must be a positive number of seconds");
  let prs;
  let expected;
  try {
    if (values.prs || values["prs-file"]) prs = parsePrList(values.prs ?? JSON.parse(fs.readFileSync(values["prs-file"], "utf8")).join(","));
    expected = JSON.parse(fs.readFileSync(values.expected, "utf8")).expectedFailures;
  } catch (error) {
    fail(error.message);
  }
  try {
    const result = await forkMergeCheck({ fork: path.resolve(values.fork), base: values.base, prs, remote: values.remote, testCmd: values["test-cmd"], expected, timeoutMs: timeout * 1000 });
    return result.exitCode;
  } catch (error) {
    process.stderr.write(`fork-merge-check: ${error.message}\n`);
    return 2;
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  process.exitCode = await main(process.argv.slice(2));
}
