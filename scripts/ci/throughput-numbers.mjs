#!/usr/bin/env node
import fs from "node:fs";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { parseArgs } from "node:util";

const USAGE = `usage: node scripts/ci/throughput-numbers.mjs [<subcommand> [options]]

Prints the three numbers of docs/engineering/workflow-throughput-design.md,
each with n and its date range. With no subcommand it prints all three.

  cargo-minutes [--ledger <file>]
      Local minutes of cargo commands per merged PR that has at least one
      line in the run ledger: ledger seconds of commands starting with
      "cargo " summed by branch, joined to the merged PR of that branch.
      The ledger is $IQLEB_RUN_LEDGER when set, else iqleb-runs.jsonl in the
      Git common directory.
  first-commit-to-merge [--count 200] [--max-lines 300] [--until <ISO date>]
      Median and quartiles of hours from the first commit to the merge, over
      the product-code PRs under --max-lines changed lines among the --count
      PRs last merged. --until drops PRs merged after that date (a bare date
      keeps that whole UTC day) before taking the last --count.
  regressions [--since <ISO date>] [--until <ISO date>]
      Issues labelled regression created in the range per 100 PRs merged in
      the range; by default the 30 days ending today.

Reads GitHub through "gh api graphql". Exit 0 when done, 1 when gh fails,
2 on a usage error.`;

export const REPO = { owner: "Iqleb", name: "Iqleb" };
const DAY = 86400000;

const gh = (args) => spawnSync("gh", args, { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], maxBuffer: 256 * 1024 * 1024 });

export function graphql(run, query, variables = {}) {
  const args = ["api", "graphql", "-f", `query=${query}`];
  for (const [key, value] of Object.entries(variables)) if (value !== null && value !== undefined) args.push("-f", `${key}=${value}`);
  const result = run(args);
  if (result.error || result.status !== 0) throw new Error(`gh api graphql failed: ${(result.error?.message ?? result.stderr ?? "").trim()}`);
  return JSON.parse(result.stdout).data;
}

export function quantile(values, fraction) {
  const sorted = [...values].sort((a, b) => a - b);
  if (sorted.length === 0) return null;
  const index = (sorted.length - 1) * fraction;
  const low = Math.floor(index);
  return sorted[low] + (sorted[Math.min(low + 1, sorted.length - 1)] - sorted[low]) * (index - low);
}

const fixed = (value) => (value === null ? "n/a" : value.toFixed(2));

export function untilCut(value) {
  if (value === undefined) return Infinity;
  const time = Date.parse(value);
  if (Number.isNaN(time)) throw new RangeError(`not an ISO date: ${value}`);
  return /^\d{4}-\d{2}-\d{2}$/.test(value) ? time + DAY - 1 : time;
}

function pageMerged(run, fields, done) {
  const query = `query($c:String){repository(owner:"${REPO.owner}",name:"${REPO.name}"){pullRequests(states:MERGED,first:20,after:$c,orderBy:{field:UPDATED_AT,direction:DESC}){pageInfo{endCursor hasNextPage}nodes{updatedAt mergedAt ${fields}}}}}`;
  const prs = [];
  let cursor = null;
  for (;;) {
    const page = graphql(run, query, { c: cursor }).repository.pullRequests;
    prs.push(...page.nodes);
    cursor = page.pageInfo.endCursor;
    if (!page.pageInfo.hasNextPage || page.nodes.length === 0 || done(prs, page.nodes.at(-1).updatedAt)) return prs;
  }
}

const tooling = (p) => /(^|\/)(AGENTS|CLAUDE)\.md$/.test(p) || /^(scripts|xtask|\.agents|\.claude|\.codex|\.githooks|\.github)\//.test(p) || p === "docs/ci.md" || /^docs\/(ci|contributing)\//.test(p);
const product = (p) => !tooling(p) && (/^(addons|addon-author|addon-runner|core|core-formats|cli|iqleb-image|src|src-tauri|public|bench|completions|man|data|tools)\//.test(p) || (/^docs\//.test(p) && p !== "docs/README.md") || ["README.md", "SECURITY.md", "DESIGN.md", "index.html"].includes(p));
const code = (p) => product(p) && !/^docs\//.test(p) && !/\.md$/.test(p);

export function classify(paths) {
  const t = paths.some(tooling);
  const p = paths.some(product);
  if (t && p) return "mixed";
  if (t) return "tooling";
  if (p) return paths.some(code) ? "product-code" : "product-docs";
  return "other";
}

export function firstCommitToMerge(run, { count = 200, maxLines = 300, until } = {}) {
  const cut = untilCut(until);
  const kept = (prs) => prs.filter((pr) => Date.parse(pr.mergedAt) <= cut);
  const fields = "createdAt additions deletions files(first:100){nodes{path}} commits(first:100){nodes{commit{authoredDate}}}";
  const prs = kept(
    pageMerged(run, fields, (all, oldest) => {
      const last = kept(all).map((pr) => pr.mergedAt).sort().reverse()[count - 1];
      return last !== undefined && oldest < last;
    }),
  )
    .sort((a, b) => b.mergedAt.localeCompare(a.mergedAt))
    .slice(0, count);
  const hours = prs
    .filter((pr) => classify(pr.files.nodes.map((file) => file.path)) === "product-code" && pr.additions + pr.deletions < maxLines)
    .map((pr) => (Date.parse(pr.mergedAt) - Math.min(Date.parse(pr.createdAt), ...pr.commits.nodes.map((c) => Date.parse(c.commit.authoredDate)))) / 36e5);
  return { from: prs.at(-1)?.mergedAt ?? "n/a", to: prs[0]?.mergedAt ?? "n/a", merged: prs.length, n: hours.length, maxLines, median: quantile(hours, 0.5), p25: quantile(hours, 0.25), p75: quantile(hours, 0.75) };
}

export function readLedger(file) {
  return fs
    .readFileSync(file, "utf8")
    .split(/\r?\n/)
    .filter((line) => line.trim() !== "")
    .flatMap((line) => {
      try {
        return [JSON.parse(line)];
      } catch {
        return [];
      }
    });
}

export function cargoMinutes(run, entries) {
  const cargo = entries.filter((entry) => !entry.lock && /^cargo\s/.test(entry.command ?? "") && Number.isFinite(entry.seconds));
  const earliest = cargo.map((entry) => entry.start).sort((a, b) => Date.parse(a) - Date.parse(b))[0];
  const merged = earliest === undefined ? [] : pageMerged(run, "headRefName", (_, oldest) => Date.parse(oldest) < Date.parse(earliest));
  merged.sort((a, b) => a.mergedAt.localeCompare(b.mergedAt));
  const seconds = new Map();
  for (const entry of cargo) {
    const pr = merged.find((candidate) => candidate.headRefName === entry.branch && Date.parse(candidate.mergedAt) >= Date.parse(entry.start));
    if (pr) seconds.set(pr, (seconds.get(pr) ?? 0) + entry.seconds);
  }
  const prs = [...seconds.keys()].sort((a, b) => a.mergedAt.localeCompare(b.mergedAt));
  const minutes = prs.map((pr) => seconds.get(pr) / 60);
  const total = minutes.reduce((sum, value) => sum + value, 0);
  return { from: prs[0]?.mergedAt ?? "n/a", to: prs.at(-1)?.mergedAt ?? "n/a", n: prs.length, median: quantile(minutes, 0.5), mean: prs.length ? total / prs.length : null, total };
}

export function regressions(run, { since, until }) {
  const range = `${since}..${until}`;
  const repo = `repo:${REPO.owner}/${REPO.name}`;
  const data = graphql(run, "query($a:String!,$b:String!){regressions:search(type:ISSUE,query:$a,first:0){issueCount} merged:search(type:ISSUE,query:$b,first:0){issueCount}}", {
    a: `${repo} is:issue label:regression created:${range}`,
    b: `${repo} is:pr is:merged merged:${range}`,
  });
  const count = data.regressions.issueCount;
  const merged = data.merged.issueCount;
  return { since, until, regressions: count, merged, per100: merged ? (count * 100) / merged : null };
}

export const render = {
  "cargo-minutes": (r) => `cargo-minutes: merged ${r.from} to ${r.to}: PRs with a ledger line n=${r.n} cargo minutes per PR median=${fixed(r.median)} mean=${fixed(r.mean)} total=${r.total.toFixed(2)}`,
  "first-commit-to-merge": (r) => `first-commit-to-merge: merged ${r.from} to ${r.to} (${r.merged} PRs): product-code <${r.maxLines} lines n=${r.n} hours median=${fixed(r.median)} p25=${fixed(r.p25)} p75=${fixed(r.p75)}`,
  regressions: (r) => `regressions: ${r.since} to ${r.until}: issues labelled regression=${r.regressions} merged PRs=${r.merged} per 100 merged PRs=${fixed(r.per100)}`,
};

function defaultLedger() {
  if (process.env.IQLEB_RUN_LEDGER) return path.resolve(process.env.IQLEB_RUN_LEDGER);
  const result = spawnSync("git", ["rev-parse", "--path-format=absolute", "--git-common-dir"], { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] });
  return result.status === 0 ? path.join(result.stdout.trim(), "iqleb-runs.jsonl") : null;
}

const isoDay = (time) => new Date(time).toISOString().slice(0, 10);

export function measure(name, values, run = gh, now = Date.now()) {
  if (name === "first-commit-to-merge") {
    const count = Number(values.count ?? 200);
    const maxLines = Number(values["max-lines"] ?? 300);
    if (!Number.isInteger(count) || count < 1 || !Number.isInteger(maxLines) || maxLines < 1) throw new RangeError("--count and --max-lines take a positive integer");
    return firstCommitToMerge(run, { count, maxLines, until: values.until });
  }
  if (name === "regressions") {
    const until = values.until ?? isoDay(now);
    const since = values.since ?? isoDay(untilCut(until) + 1 - 30 * DAY);
    untilCut(since);
    untilCut(until);
    return regressions(run, { since, until });
  }
  const file = values.ledger ?? defaultLedger();
  if (!file || !fs.existsSync(file)) throw new RangeError(`no run ledger at ${file ?? "the Git common directory"}`);
  return cargoMinutes(run, readLedger(file));
}

function main() {
  const fail = (code, message) => {
    process.stderr.write(`${message}\n`);
    process.exit(code);
  };
  let parsed;
  try {
    parsed = parseArgs({ allowPositionals: true, options: { ledger: { type: "string" }, count: { type: "string" }, "max-lines": { type: "string" }, since: { type: "string" }, until: { type: "string" }, help: { type: "boolean", short: "h" } } });
  } catch (error) {
    fail(2, `${error.message}\n${USAGE}`);
  }
  const { values, positionals } = parsed;
  if (values.help) return process.stdout.write(`${USAGE}\n`);
  const names = positionals.length ? positionals : Object.keys(render);
  for (const name of names) if (!render[name] || positionals.length > 1) fail(2, `unknown subcommand: ${positionals.join(" ")}\n${USAGE}`);
  for (const name of names) {
    try {
      process.stdout.write(`${render[name](measure(name, values))}\n`);
    } catch (error) {
      if (positionals.length) fail(error instanceof RangeError ? 2 : 1, error.message);
      process.stdout.write(`${name}: ${error.message}\n`);
      process.exitCode = 1;
    }
  }
}

if (process.argv[1] && fs.realpathSync(process.argv[1]) === import.meta.filename) main();
