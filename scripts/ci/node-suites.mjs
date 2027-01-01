#!/usr/bin/env node
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync } from "node:fs";
import { availableParallelism, tmpdir } from "node:os";
import path from "node:path";
import { run } from "node:test";
import { spec } from "node:test/reporters";
import { pathToFileURL } from "node:url";

const USAGE = `usage: node scripts/ci/node-suites.mjs [--base <ref>] [--json] [--run all|selected|prose] [--trace]

Selects the Node test suites that a change can affect. The changed paths come
from stdin, one per line, or with --base from git: the diff against the merge
base of <ref> and HEAD, plus uncommitted and untracked files.
Without --run it prints the selection. --run all runs every suite and reports
a failed suite that the selection left out as MISS. --run selected runs the
selection alone. --run prose is for a change that preflight has proven to be
inert contributor prose: when every changed path is an audited guide, it leaves
out the selected suites whose tests assert nothing about its text. --trace, with --run, reports each
repository file that a suite reads and the selection does not know about as
UNDECLARED.
Exit 0 on success, 1 on a failed suite, a miss or an undeclared read, 2 on a
usage or git error.
`;
const ROOT = path.resolve(import.meta.dirname, "../..");
const SUITE = /\.test\.mjs$/;

export const INTEGRITY = [
  "scripts/ci/auto-label-map.test.mjs",
  "scripts/ci/classify-changes.test.mjs",
  "scripts/ci/repository-integrity.test.mjs",
];

export const DECLARED_INPUTS = {
  "scripts/agent-issue.test.mjs": [".github/ISSUE_TEMPLATE/"],
  "scripts/ci/comment-gates.test.mjs": [".claude/hooks/", ".codex/hooks/", ".githooks/", "scripts/agent-hooks/"],
  "scripts/ci/docs-lint.test.mjs": ["scripts/ci/"],
  "scripts/ci/issue-forms-check.test.mjs": [".github/ISSUE_TEMPLATE/"],
  "scripts/ci/issue-yield.test.mjs": ["core-formats/src/input_format.rs"],
  "scripts/ci/pr-body-check.test.mjs": ["*.md", "*/views.rs"],
  "scripts/ci/pr-body-sweep.test.mjs": ["*.md"],
  "scripts/ci/pr-contract.test.mjs": ["*.md", "scripts/ci/fixtures/"],
  "scripts/ci/withheld-hooks.test.mjs": [".githooks/"],
  "scripts/contact-sheet.test.mjs": ["docs/design/contact-sheet.md"],
  "scripts/corpus-marker-sheets.test.mjs": ["docs/reference/formats/"],
  "scripts/linux/build-deb.test.mjs": ["Cargo.toml", "scripts/linux/docker/", "src-tauri/tauri.conf.json"],
  "scripts/linux/deb-checks.test.mjs": ["src-tauri/linux/"],
  "scripts/linux/e2e-deb.test.mjs": ["scripts/linux/docker/"],
  "website/test/build.test.mjs": ["app-icon.svg", "public/licenses/", "src/assets/fonts/", "src/styles/brand-tokens.css", "website/"],
  "website/test/resolve.test.mjs": ["website/"],
};

export const RUN_ALL = [
  ".gitattributes",
  ".github/actions/",
  ".github/workflows/",
  "package.json",
  "rust-toolchain.toml",
  "scripts/ci/node-suites",
  "xtask/src/preflight/",
];

export const PRODUCT = [
  "addon-author/",
  "addon-runner/",
  "addons/",
  "bench/",
  "cli/",
  "completions/",
  "core-formats/",
  "core/",
  "data/",
  "docs/",
  "iqleb-image/",
  "man/",
  "public/",
  "src-tauri/",
  "src/",
  "tools/",
  "xtask/",
];

const TOOLING = /^(?:scripts|\.agents|\.claude|\.codex|\.githooks)\//;
const FOLLOWED = /\.(?:mjs|sh)$|^\.githooks\//;
const IMPORT = /(?:\bfrom|\bimport)\s*\(?\s*["'](\.[^"']+)["']/g;
const QUOTED = /["'`]([\w.@/-]+)["'`]/g;
const BARE = /[\w.@-]+(?:\/[\w.@-]+)+/g;
const JOINED = /(?:["'][\w.@/-]+["']\s*,\s*)+["'][\w.@/-]+["']/g;
const matches = (patterns, file) => patterns.some((pattern) => (pattern.startsWith("*") ? file.endsWith(pattern.slice(1)) : file.startsWith(pattern)));

export function trackedFiles(root = ROOT) {
  const listed = execFileSync("git", ["ls-files", "--cached", "--others", "--exclude-standard", "-z"], { cwd: root, encoding: "utf8", maxBuffer: 1 << 28 });
  return [...new Set(listed.split("\0"))].filter((file) => file && existsSync(path.join(root, file)));
}

function references(file, source, tooling) {
  const found = new Set();
  const add = (name, bases, wanted) => {
    for (const base of bases) {
      const target = path.posix.join(base, name);
      if (wanted(target)) found.add(target);
    }
  };
  const here = path.posix.dirname(file);
  for (const [, name] of source.matchAll(IMPORT)) add(name, [here], (target) => tooling.has(target));
  const names = [...source.matchAll(QUOTED)].map(([, name]) => name);
  const joined = [...source.matchAll(JOINED)].map(([list]) => [...list.matchAll(QUOTED)].map(([, name]) => name).join("/"));
  const bare = file.endsWith(".mjs") ? [] : [...source.replace(/\$\{?\w+\}?\//g, "").matchAll(BARE)].map(([name]) => name);
  for (const name of [...names, ...joined, ...bare]) add(name, [here, ".", "scripts", "scripts/ci"], (target) => tooling.has(target) && !SUITE.test(target));
  return found;
}

export function suiteInputs(files, read) {
  const tooling = new Set(files.filter((file) => TOOLING.test(file)));
  const known = new Map();
  const next = (file) => {
    if (!known.has(file)) known.set(file, FOLLOWED.test(file) ? references(file, read(file), tooling) : new Set());
    return known.get(file);
  };
  return new Map(
    files.filter((file) => SUITE.test(file)).map((suite) => {
      const inputs = new Set([suite]);
      for (const file of inputs) for (const target of next(file)) inputs.add(target);
      return [suite, inputs];
    }),
  );
}

export function selectNodeSuites(paths, { files = trackedFiles(), read = (file) => readFileSync(path.join(ROOT, file), "utf8"), declared = DECLARED_INPUTS, integrity = INTEGRITY } = {}) {
  const inputs = suiteInputs(files, read);
  const all = [...inputs.keys()].sort();
  const everything = (reason) => ({ mode: "all", reason, suites: all, skipped: [], because: {} });
  if (!paths?.length) return everything("the changed paths are unknown or empty");
  const because = Object.fromEntries(all.filter((suite) => integrity.includes(suite)).map((suite) => [suite, ["integrity"]]));
  const present = new Set(files);
  for (const changed of paths) {
    if (TOOLING.test(changed) && !present.has(changed)) return everything(`${changed} was deleted or renamed`);
    if (matches(RUN_ALL, changed)) return everything(`${changed} can affect every suite`);
    const owners = all.filter((suite) => inputs.get(suite).has(changed) || matches(declared[suite] ?? [], changed));
    if (!owners.length && !matches(PRODUCT, changed) && !/^[^/]+\.md$/.test(changed)) return everything(`no suite declares ${changed}`);
    for (const suite of owners) (because[suite] ??= []).push(changed);
  }
  const suites = Object.keys(because).sort();
  return { mode: "selected", reason: `${suites.length} of ${all.length} suites`, suites, skipped: all.filter((suite) => !because[suite]), because };
}

export const PROSE_GUIDES = ["docs/contributing/workflow/developer-commands.md"];

export const PROSE_NON_READERS = [
  "scripts/ci/pr-body-check.test.mjs",
  "scripts/ci/pr-body-sweep.test.mjs",
  "scripts/ci/pr-contract.test.mjs",
];

export function suitesToRun(selection, run, paths = []) {
  if (run === "all") return [...selection.suites, ...selection.skipped].sort();
  const prose = run === "prose" && paths.length > 0 && paths.every((changed) => PROSE_GUIDES.includes(changed));
  return prose ? selection.suites.filter((suite) => !PROSE_NON_READERS.includes(suite)) : selection.suites;
}

function changedSince(base) {
  const git = (...args) => execFileSync("git", args, { cwd: ROOT, encoding: "utf8", maxBuffer: 1 << 28, stdio: ["ignore", "pipe", "pipe"] });
  const mergeBase = git("merge-base", base, "HEAD").trim();
  return [...git("diff", "--name-only", "--no-renames", "-z", mergeBase).split("\0"), ...git("ls-files", "--others", "--exclude-standard", "-z").split("\0")].filter(Boolean);
}

export function undeclaredReads(suite, traced, files, declared = DECLARED_INPUTS, integrity = INTEGRITY, inputs = suiteInputs(files, (file) => readFileSync(path.join(ROOT, file), "utf8"))) {
  if (integrity.includes(suite)) return [];
  const tracked = new Set(files);
  return [...new Set(traced)].filter((file) => tracked.has(file) && !matches(RUN_ALL, file) && !inputs.get(suite)?.has(file) && !matches(declared[suite] ?? [], file)).sort();
}

async function runSuites(suites) {
  const outcome = new Map(suites.map((suite) => [suite, { failed: false, seconds: 0 }]));
  const of = (data) => outcome.get(path.relative(ROOT, data.file ?? "").split(path.sep).join("/"));
  const started = performance.now();
  const stream = run({ files: suites.map((suite) => path.join(ROOT, suite)), concurrency: Math.max(availableParallelism() - 1, 1) });
  stream.on("test:fail", (data) => {
    const suite = of(data);
    if (suite && data.todo === undefined) suite.failed = true;
  });
  stream.on("test:summary", (data) => {
    const suite = of(data);
    if (suite) Object.assign(suite, { seconds: data.duration_ms / 1000, tests: data.counts.tests, failed: suite.failed || !data.success });
  });
  for await (const chunk of stream.compose(new spec())) process.stderr.write(chunk);
  return { outcome, seconds: (performance.now() - started) / 1000 };
}

function parse(argv) {
  const options = { json: false, trace: false };
  for (let index = 0; index < argv.length; index++) {
    if (argv[index] === "--json" || argv[index] === "--trace") options[argv[index].slice(2)] = true;
    else if (["--base", "--run"].includes(argv[index]) && argv[index + 1] !== undefined) options[argv[index].slice(2)] = argv[++index];
    else return null;
  }
  return options.run === undefined ? (options.trace ? null : options) : ["all", "selected", "prose"].includes(options.run) ? options : null;
}

async function main(argv) {
  const options = parse(argv);
  if (!options) {
    process.stderr.write(USAGE);
    return 2;
  }
  const paths = options.base ? changedSince(options.base) : readFileSync(0, "utf8").split(/\r?\n/).filter(Boolean);
  const selection = selectNodeSuites(paths);
  if (!options.run) {
    console.log(options.json ? JSON.stringify(selection) : [`node-suites: ${selection.mode}: ${selection.reason}`, ...selection.suites.map((suite) => `  ${suite}${selection.because[suite] ? `  (${selection.because[suite].slice(0, 3).join(", ")})` : ""}`)].join("\n"));
    return 0;
  }
  const suites = suitesToRun(selection, options.run, paths);
  const traces = options.trace ? mkdtempSync(path.join(tmpdir(), "node-suites-")) : null;
  try {
    process.chdir(ROOT);
    if (traces) Object.assign(process.env, { IQLEB_TRACE_ROOT: ROOT, IQLEB_TRACE_DIR: traces, NODE_OPTIONS: `--import=${pathToFileURL(path.join(import.meta.dirname, "node-suites-trace.mjs"))}` });
    const { outcome, seconds } = await runSuites(suites);
    const failed = suites.filter((suite) => outcome.get(suite).failed);
    const misses = failed.filter((suite) => selection.skipped.includes(suite));
    const files = traces ? trackedFiles() : [];
    const undeclared = traces
      ? readdirSync(traces).flatMap((name) => {
          const suite = decodeURIComponent(name);
          return undeclaredReads(suite, readFileSync(path.join(traces, name), "utf8").split("\n"), files).map((file) => ({ suite, file }));
        })
      : [];
    const timings = suites.map((suite) => ({ suite, ...outcome.get(suite) }));
    const report = { platform: process.platform, node: process.version, mode: selection.mode, reason: selection.reason, ran: suites.length, selected: selection.suites.length, seconds, failed, misses, undeclared, timings };
    if (options.json) console.log(JSON.stringify(report));
    else {
      console.log(`node-suites: ran ${suites.length}, selected ${selection.suites.length} (${selection.reason}), ${seconds.toFixed(1)}s`);
      for (const { suite, seconds: took } of timings.toSorted((a, b) => b.seconds - a.seconds).slice(0, 10)) console.log(`  ${took.toFixed(1)}s  ${suite}`);
      for (const suite of misses) console.log(`MISS ${suite}`);
      for (const { suite, file } of undeclared) console.log(`UNDECLARED ${suite} reads ${file}`);
    }
    return failed.length || undeclared.length ? 1 : 0;
  } finally {
    if (traces) rmSync(traces, { recursive: true, force: true });
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  process.exitCode = await main(process.argv.slice(2)).catch((error) => {
    console.error(`node-suites: ${error.message}`);
    return 2;
  });
}
