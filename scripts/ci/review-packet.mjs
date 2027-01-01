#!/usr/bin/env node
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import { parseArgs } from "node:util";
import { plan } from "./change-impact.mjs";
import { APPLICABLE_SECTIONS, SECTIONS, riskOf, written } from "./pr-contract.mjs";

const USAGE = `usage: node scripts/ci/review-packet.mjs packet --base <sha> --head <sha> --body <file> [--jobs <file>] [--root <dir>]
       node scripts/ci/review-packet.mjs settle --packet <file> --review <file>

packet prints the review packet of a PR as JSON: revisions, changed files, risk,
expected jobs with their state, edited test files and the author's claims. --jobs
names a JSON array of {name, conclusion, head}; the caller vouches for it.
settle turns a reviewer's JSON reply into a verdict bound to that packet.
Makes no network call and runs no code of the PR. Exit 0 for a packet or a pass,
1 when the verdict blocks, 2 on a usage or git error, 3 when no usable review
exists. docs/ci/gates/pr-and-script-gates.md describes both formats.`;
const TEST_PATH = /(?:^|\/)tests?(?:\/|\.rs$)|_tests?\.rs$|\.test\.[cm]?[jt]sx?$/;
const STATES = { pass: "pass", success: "pass", fail: "fail", failure: "fail", cancelled: "fail", timed_out: "fail", skip: "skip", skipped: "skip" };
const WORST = ["fail", "unknown", "stale", "missing", "skip", "pass"];

function git(root, args, accepted = [0]) {
  const result = spawnSync("git", args, { cwd: root, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], maxBuffer: 1 << 30 });
  if (!accepted.includes(result.status)) throw new Error(`git ${args.join(" ")}: ${result.error?.message ?? result.stderr.trim()}`);
  return result;
}

function mergedTree(root, base, head) {
  const [tree, ...conflicts] = git(root, ["merge-tree", "--write-tree", "--name-only", "--no-messages", "-z", base, head], [0, 1]).stdout.split("\0").filter(Boolean);
  if (conflicts.length > 0) throw new Error(`the head conflicts with the base: ${conflicts.join(", ")}`);
  return tree;
}

function changedFiles(root, range) {
  const diff = (format) => git(root, ["diff", "--no-renames", "-z", format, range]).stdout.split("\0").filter(Boolean);
  const names = diff("--name-status");
  const status = new Map(names.flatMap((entry, index) => (index % 2 === 0 ? [[names[index + 1], entry]] : [])));
  return diff("--numstat").map((entry) => {
    const [added, removed, ...rest] = entry.split("\t");
    const file = rest.join("\t");
    const count = (text) => (text === "-" ? null : Number(text));
    return { path: file, status: status.get(file), added: count(added), removed: count(removed) };
  });
}

function jobStates(expected, jobs, head) {
  const stateOf = (job) => (job.head === head ? (STATES[job.conclusion] ?? "unknown") : "stale");
  return [...new Set([...expected, ...jobs.map((job) => job.name)])].map((name) => {
    const states = jobs.filter((job) => job.name === name).map(stateOf);
    return { name, expected: expected.includes(name), state: WORST.find((state) => states.includes(state)) ?? "missing" };
  });
}

export function buildPacket({ root = ".", base, head, body, jobs = [] }) {
  const commit = (ref) => git(root, ["rev-parse", "--verify", "--end-of-options", `${ref}^{commit}`]).stdout.trim();
  const revisions = { base: commit(base), head: commit(head) };
  revisions.mergeBase = git(root, ["merge-base", revisions.base, revisions.head]).stdout.trim();
  revisions.mergedTree = mergedTree(root, revisions.base, revisions.head);
  const files = changedFiles(root, `${revisions.mergeBase}..${revisions.head}`);
  const paths = files.map((file) => file.path);
  const impact = plan(paths);
  return {
    schema: "iqleb-review-packet-v1",
    revisions,
    risk: riskOf(paths),
    files,
    editedTests: files.filter((file) => TEST_PATH.test(file.path) && file.removed !== 0).map((file) => file.path),
    families: impact.families,
    jobs: jobStates(impact.selected.map(({ step }) => step), jobs, revisions.head),
    claims: Object.fromEntries([...SECTIONS, ...APPLICABLE_SECTIONS].map((title) => [title, written(body, title)])),
  };
}

export const packetId = (packet) => createHash("sha256").update(JSON.stringify(packet)).digest("hex");

const filled = (value) => typeof value === "string" && value.trim() !== "";
const listOf = (value, valid) => Array.isArray(value) && value.every((entry) => entry !== null && valid(entry));

export function settle(packet, review) {
  const verdict = { schema: "iqleb-review-verdict-v1", packet: packetId(packet), head: packet.revisions.head, mergedTree: packet.revisions.mergedTree };
  const unavailable = (reason) => ({ ...verdict, outcome: "unavailable", reason });
  if (filled(review?.unavailable)) return unavailable(review.unavailable);
  const { defects, unresolved, advisory } = review ?? {};
  const complete =
    review?.unavailable === undefined &&
    filled(review?.packet) &&
    listOf(defects, (entry) => filled(entry.path) && filled(entry.trigger) && filled(entry.consequence)) &&
    listOf(unresolved, (entry) => filled(entry.evidence) && filled(entry.reason)) &&
    listOf(advisory, filled);
  if (!complete) return unavailable("the reply does not follow the review schema");
  if (review.packet !== verdict.packet) return unavailable(`the reply is about another packet: ${review.packet}`);
  const outcome = defects.length > 0 ? "defects" : unresolved.length > 0 && packet.risk.level === "high" ? "unresolved" : "pass";
  return { ...verdict, outcome, defects, unresolved, advisory };
}

function parsed(text) {
  try {
    return JSON.parse(text);
  } catch {
    return null;
  }
}

function main(argv) {
  const { values, positionals } = parseArgs({ args: argv, allowPositionals: true, options: Object.fromEntries(["base", "head", "body", "jobs", "root", "packet", "review"].map((name) => [name, { type: "string" }])) });
  const read = (name) => {
    if (values[name] === undefined) throw new Error(`--${name} is required\n${USAGE}`);
    return fs.readFileSync(values[name], "utf8");
  };
  const [command] = positionals;
  if (command === "packet" && values.base !== undefined && values.head !== undefined) {
    const jobs = values.jobs === undefined ? [] : JSON.parse(read("jobs"));
    process.stdout.write(`${JSON.stringify(buildPacket({ root: values.root, base: values.base, head: values.head, body: read("body"), jobs }), null, 2)}\n`);
    return 0;
  }
  if (command !== "settle") throw new Error(USAGE);
  const verdict = settle(JSON.parse(read("packet")), parsed(read("review")));
  process.stdout.write(`${JSON.stringify(verdict, null, 2)}\n`);
  return { pass: 0, unavailable: 3 }[verdict.outcome] ?? 1;
}

if (process.argv[1] && fs.realpathSync(process.argv[1]) === import.meta.filename) {
  try {
    process.exitCode = main(process.argv.slice(2));
  } catch (error) {
    process.stderr.write(`${error.message}\n`);
    process.exitCode = 2;
  }
}
