#!/usr/bin/env node
import { spawnSync } from "node:child_process";

const LIGHT = /^(docs|scripts)\/|^[^/]+\.md$/;
const FULL = /\.rs$|^THIRD-PARTY-NOTICES\.md$|^scripts\/ci\/classify-changes\.mjs$/i;
const LIGHT_PASS = 3;

const git = (...args) => spawnSync("git", args, { encoding: "utf8", stdio: ["ignore", "pipe", "inherit"], maxBuffer: 1 << 28 });

function check(script, args, input) {
  process.stdout.write(`\n==> node scripts/ci/${script} ${args.join(" ")}\n`);
  const { status } = spawnSync(process.execPath, [`scripts/ci/${script}`, ...args], { input: input ?? "", stdio: ["pipe", "inherit", "inherit"] });
  if (status !== 0) process.stdout.write(`FAIL  ${script}\n`);
  return status === 0;
}

function stagedFiles(...filter) {
  const { status, stdout } = git("diff", "--cached", "--name-only", "--no-renames", "-z", ...filter);
  if (status !== 0) throw new Error(`git diff --cached exited ${status}`);
  return stdout.split("\0").filter(Boolean);
}

function mergedMain() {
  const announced = Object.keys(process.env).filter((name) => name.startsWith("GITHEAD_")).map((name) => name.slice(8));
  if (announced.length > 1) return [];
  const head = announced[0] ?? git("rev-parse", "-q", "--verify", "MERGE_HEAD").stdout.trim();
  return head && spawnSync("git", ["merge-base", "--is-ancestor", head, "refs/remotes/origin/main"]).status === 0 ? [head] : [];
}

const main = mergedMain();
const staged = stagedFiles(...main);
const merging = !main.length && (Boolean(process.env.IQLEB_PRE_MERGE) || git("rev-parse", "-q", "--verify", "MERGE_HEAD").status === 0);
const light = !merging && staged.length > 0 && staged.every((file) => LIGHT.test(file) && !FULL.test(file) && !file.includes("\n"));

if (light) {
  const present = stagedFiles("--diff-filter=d", ...main);
  const passed = [check("test-hygiene.mjs", ["--staged"]), present.length === 0 || check("docs-lint.mjs", [], present.join("\n"))];
  process.exitCode = passed.every(Boolean) ? LIGHT_PASS : 1;
}
