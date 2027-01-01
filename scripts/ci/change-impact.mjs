#!/usr/bin/env node
import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { appendFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { classify, isReadByPageTest } from "./classify-changes.mjs";
import { writeAccess } from "./write-access.mjs";

const ALWAYS = [
  "node-script-tests",
  "docs-lint",
  "conflict-markers",
  "test-hygiene",
  "module-graph",
  "test-registry",
  "lock-packages",
  "network-crates",
  "third-party-notices",
];
const RUST = [
  "fmt",
  "clippy",
  "clippy-features",
  "test",
  "closure-copies",
  "ipc-contract",
  "msrv",
  "fuzzing-build",
  "api-surface",
  "alloc-lint",
  "pe-imports",
  "other-platform",
];
const FRONTEND = ["typecheck", "frontend", "gui-smoke"];
export const STEPS = [...ALWAYS, ...RUST, ...FRONTEND, "independent-readers", "mockdata", "deny"];

export const HOSTED_JOBS = {
  rust: ["fmt", "clippy", "clippy-features", "test", "closure-copies", "fuzzing-build"],
  frontend: FRONTEND,
  msrv: ["msrv"],
  "supply-chain": ["deny"],
  "python-mockdata": ["mockdata"],
  "docs-lint": ["docs-lint"],
  "node-script-tests": ["node-script-tests"],
};
const HOSTED_ROUTES = { "sparse-package": "windows_package", "workflow-lint": "workflows" };

const under = (p, ...dirs) => dirs.some((dir) => p.startsWith(dir));

const FAMILIES = [
  ["verification-tooling", (p) => under(p, "scripts/", "xtask/", ".github/", ".githooks/", ".agents/", ".claude/", ".codex/") || /(^|\/)(AGENTS|CLAUDE)\.md$/.test(p), STEPS],
  ["manifest-or-toolchain", (p) => /(^|\/)(Cargo\.(toml|lock)|package\.json|pnpm-(lock|workspace)\.yaml|tsconfig[^/]*\.json|vite\.config\.[^/]+|vitest\.config\.[^/]+)$|^(rust-toolchain|deny)\.toml$|^\.cargo\//.test(p), STEPS],
  ["datasets", (p) => under(p, "data/test_datasets/"), [...RUST, "mockdata"]],
  ["shared-fixtures", (p) => under(p, "core/tests/fixtures/", "core/tests/common/", "core/fuzz/") || /^[^/]+\/tests\/(.*\/)?support\//.test(p), RUST],
  ["mockdata", (p) => under(p, "tools/mockdata/"), ["mockdata"]],
  ["generated-or-formats", (p) => under(p, "core-formats/") || /^src\/[^/]+\.generated\.ts$/.test(p), [...RUST, ...FRONTEND]],
  ["locales", (p) => /^src\/(i18n[./]|locales\/)/.test(p), [...FRONTEND, "test"]],
  ["bundled-notices", (p) => under(p, "public/licenses/") || p === "THIRD-PARTY-NOTICES.md", [...RUST, ...FRONTEND]],
  ["frontend", (p) => under(p, "src/", "public/") || p === "index.html", [...FRONTEND, "test"]],
  ["desktop", (p) => under(p, "src-tauri/"), [...RUST, ...FRONTEND]],
  ["design-pages", (p) => p === "DESIGN.md" || under(p, "docs/design/"), [...FRONTEND, "test"]],
  ["page-test-reads", isReadByPageTest, [...RUST, ...FRONTEND]],
  ["rust", (p) => under(p, "addons/", "addon-runner/", "addon-author/", "core/", "cli/", "iqleb-image/", "bench/"), RUST],
  ["api-surface-list", (p) => p === "docs/architecture/library-api-surface.tsv", ["api-surface", "test"]],
  ["prose", (p) => under(p, "docs/reference/", "docs/architecture/notes.md", "docs/engineering/foreign-detail-sites.md") || (p.endsWith(".md") && (under(p, "docs/") || !p.includes("/"))), ["test"]],
];

const READERS = ["core/", "core-formats/", "iqleb-image/"];

export function familyOf(changed) {
  return FAMILIES.find(([, matches]) => matches(changed))?.[0] ?? "unrecognized";
}

function stepsFor(changed) {
  const steps = FAMILIES.find(([, matches]) => matches(changed))?.[2] ?? STEPS;
  return steps !== STEPS && under(changed, ...READERS) ? [...steps, "independent-readers"] : steps;
}

export function plan(changes, { quarantined = [], selectNodeSuites = () => "all", broadReason } = {}) {
  const paths = changes ?? [];
  const reasons = new Map(ALWAYS.map((step) => [step, ["always runs"]]));
  const broad = [];
  const add = (step, reason) => reasons.set(step, [...(reasons.get(step) ?? []), reason]);
  const widen = (reason) => {
    broad.push(reason);
    for (const step of STEPS) add(step, reason);
  };
  if (broadReason || paths.length === 0) widen(broadReason ?? "the diff is missing or empty");
  for (const changed of paths) {
    const family = familyOf(changed);
    if (stepsFor(changed) === STEPS) widen(`${changed}: ${family}`);
    else if (quarantined.includes(family)) widen(`${changed}: ${family} has an unresolved miss`);
    else for (const step of stepsFor(changed)) add(step, `${changed}: ${family}`);
  }
  const routes = classify(paths);
  return {
    mode: "shadow",
    authoritative: "full",
    broad,
    selected: STEPS.filter((step) => reasons.has(step)).map((step) => ({ step, reasons: [...new Set(reasons.get(step))] })),
    excluded: STEPS.filter((step) => !reasons.has(step)).map((step) => ({ step, reason: "no changed path's family requires it" })),
    hosted: [
      ...Object.keys(HOSTED_JOBS).filter((job) => HOSTED_JOBS[job].some((step) => reasons.has(step))),
      ...Object.keys(HOSTED_ROUTES).filter((job) => broad.length > 0 || routes[HOSTED_ROUTES[job]]),
    ],
    families: [...new Set(paths.map(familyOf))].sort(),
    rustPackages: classify([]).rust_packages,
    testTargets: "all",
    nodeSuites: broad.length > 0 ? "all" : selectNodeSuites(paths),
    paths,
  };
}

export function isSampled(sha) {
  return createHash("sha256").update(sha).digest().readUInt32BE(0) % 10 === 0;
}

export function quarantinedFamilies(records) {
  const open = records.flatMap((record) =>
    record.misses
      .filter((step) => !plan(record.paths).selected.some((job) => job.step === step))
      .flatMap(() => record.paths.map(familyOf)),
  );
  return [...new Set(open)].sort();
}

export function compare(selection, results, sha) {
  const outcomes = new Map(results.map(({ name, outcome }) => [name.replace(/ \(.*$/, ""), outcome]));
  const excluded = selection.excluded.map(({ step }) => step);
  return {
    sha,
    sampled: excluded.length > 0 && isSampled(sha),
    paths: selection.paths,
    selected: selection.selected.map(({ step }) => step),
    excluded,
    inventory: [...outcomes].map(([step, outcome]) => ({ step, outcome })),
    misses: excluded.filter((step) => outcomes.get(step) === "fail"),
    gaps: excluded.filter((step) => !["pass", "fail"].includes(outcomes.get(step))),
  };
}

export function parseNameStatus(text) {
  const fields = text.split("\0").filter(Boolean);
  const paths = [];
  for (let i = 0; i < fields.length; ) {
    const count = /^[RC]/.test(fields[i]) ? 2 : 1;
    paths.push(...fields.slice(i + 1, i + 1 + count));
    i += 1 + count;
  }
  return paths;
}

const git = (cwd, ...args) => execFileSync("git", args, { cwd, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });

export function changedPaths(cwd, base) {
  try {
    const from = git(cwd, "merge-base", base, "HEAD").trim();
    const tracked = parseNameStatus(git(cwd, "diff", "--name-status", "-z", "-M", from));
    const untracked = git(cwd, "ls-files", "--others", "--exclude-standard", "-z").split("\0").filter(Boolean);
    return [...new Set([...tracked, ...untracked])];
  } catch {
    return null;
  }
}

async function trustedRules(cwd, base) {
  const dir = mkdtempSync(path.join(tmpdir(), "change-impact-"));
  try {
    mkdirSync(path.join(dir, "scripts", "ci"), { recursive: true });
    for (const name of ["change-impact.mjs", "classify-changes.mjs", "write-access.mjs"]) {
      writeFileSync(path.join(dir, "scripts", "ci", name), git(cwd, "show", `${base}:scripts/ci/${name}`));
    }
    return await import(pathToFileURL(path.join(dir, "scripts", "ci", "change-impact.mjs")).href);
  } catch {
    return null;
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

function readLog(file) {
  let text = "";
  try {
    text = readFileSync(file, "utf8");
  } catch (error) {
    if (error.code !== "ENOENT") throw error;
  }
  const records = [];
  let damaged = false;
  for (const line of text.split("\n").filter(Boolean)) {
    try {
      records.push(JSON.parse(line));
    } catch {
      damaged = true;
    }
  }
  return { records, damaged };
}

const REPO = "Iqleb/Iqleb";
const RECORD_ISSUE = 6314;
const RECORD_PREFIX = "IMPACT-SHADOW ";
const COMMENT_LIMIT = 60_000;

function ghApi(method, route, body) {
  const result = spawnSync("gh", ["api", "-X", method, route, ...(body ? ["--input", "-"] : [])], {
    input: body ? JSON.stringify(body) : "",
    encoding: "utf8",
    timeout: 20_000,
    maxBuffer: 16 * 1024 * 1024,
  });
  if (result.status !== 0) throw new Error(result.stderr?.trim() || result.error?.message || "gh api failed");
  return JSON.parse(result.stdout);
}

export function isSharedRemote(url) {
  return new RegExp(`[/:]${REPO}(\\.git)?/?$`, "i").test(url.trim());
}

function sharesRecords(cwd) {
  try {
    return isSharedRemote(git(cwd, "remote", "get-url", "origin"));
  } catch {
    return false;
  }
}

export function readShared(api = ghApi) {
  const mayRecord = writeAccess(api, REPO);
  const records = [];
  let damaged = false;
  for (let page = 1; ; page += 1) {
    const comments = api("GET", `repos/${REPO}/issues/${RECORD_ISSUE}/comments?per_page=100&page=${page}`);
    for (const { body, user } of comments) {
      const line = (body ?? "").split(/\r?\n/, 1)[0];
      if (!line.startsWith(RECORD_PREFIX) || !mayRecord(user?.login)) continue;
      try {
        const record = JSON.parse(line.slice(RECORD_PREFIX.length));
        if (![record.paths, record.misses, record.gaps].every(Array.isArray)) throw new Error("not a record");
        records.push(record);
      } catch {
        damaged = true;
      }
    }
    if (comments.length < 100) return { records, damaged };
  }
}

export function share({ sha, sampled, paths, misses, gaps }, known, api = ghApi) {
  if (!sampled && misses.length === 0) return false;
  const covers = (other) => misses.every((step) => other.misses.includes(step)) && paths.every((file) => other.paths.includes(file));
  if (known.some((other) => other.sha === sha && covers(other))) return false;
  const body = `${RECORD_PREFIX}${JSON.stringify({ sha, sampled, paths, misses, gaps })}`;
  if (body.length > COMMENT_LIMIT) throw new Error(`the record of ${sha} is too long to share`);
  api("POST", `repos/${REPO}/issues/${RECORD_ISSUE}/comments`, { body });
  return true;
}

const warn = (what, error) => console.log(`impact shadow (advisory): ${what}: ${error.message.split("\n")[0]}`);

export async function main([command, ...args], { cwd = process.cwd(), api = ghApi, shared = sharesRecords(cwd) } = {}) {
  const option = (name) => args[args.indexOf(name) + 1];
  if (!["plan", "record"].includes(command) || !args.includes("--base")) {
    throw new Error("usage: change-impact.mjs plan --base <rev> | record --base <rev> --head <sha> < results.json");
  }
  const base = option("--base");
  const log = path.join(cwd, "target", "impact-shadow.jsonl");
  const rules = await trustedRules(cwd, base);
  const changes = changedPaths(cwd, base);
  const local = readLog(log);
  let remote = { records: [], damaged: false };
  if (shared) {
    try {
      remote = readShared(api);
    } catch (error) {
      if (command === "record") warn("shared records were not read", error);
    }
  }
  const records = [...local.records, ...remote.records];
  const selection = rules
    ? rules.plan(changes, {
        quarantined: rules.quarantinedFamilies(records),
        broadReason: local.damaged
          ? `${log} has an unreadable record, so a miss may be lost`
          : remote.damaged
            ? `a record on issue ${RECORD_ISSUE} is unreadable, so a miss may be lost`
            : undefined,
      })
    : plan(changes, { broadReason: "the base revision has no classifier rules" });
  if (command === "plan") {
    console.log(JSON.stringify(selection, null, 2));
    return;
  }
  const record = compare(selection, JSON.parse(readFileSync(0, "utf8")), option("--head"));
  mkdirSync(path.dirname(log), { recursive: true });
  appendFileSync(log, `\n${JSON.stringify(record)}\n`);
  console.log(`impact shadow (advisory): would exclude ${record.excluded.join(", ") || "nothing"}`);
  for (const reason of selection.broad.slice(0, 3)) console.log(`impact shadow broad: ${reason}`);
  if (record.misses.length > 0) console.log(`impact shadow MISS: ${record.misses.join(", ")} failed but was excluded`);
  if (record.sampled) console.log(`impact shadow sample: coverage gap for ${record.gaps.join(", ") || "nothing"}`);
  if (shared) {
    try {
      share(record, remote.records, api);
    } catch (error) {
      warn("the record was not shared", error);
    }
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main(process.argv.slice(2)).catch((error) => {
    console.error(error.message);
    process.exitCode = 1;
  });
}
