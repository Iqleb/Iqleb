import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { SHEETS } from "../corpus/marker-sheets-tables.mjs";
import { selectNodeSuites, suiteInputs, suitesToRun, undeclaredReads, PROSE_GUIDES, PROSE_NON_READERS } from "./node-suites.mjs";

const TREE = {
  "scripts/alpha.mjs": 'import { shared } from "./lib/shared.mjs";\n',
  "scripts/alpha.test.mjs": 'import "./alpha.mjs";\n',
  "scripts/beta.mjs": "export {};\n",
  "scripts/beta.test.mjs": 'const script = path.join(import.meta.dirname, "beta.mjs");\nconst data = path.join(import.meta.dirname, "fixtures", "beta.json");\n',
  "scripts/gamma.test.mjs": 'const hook = "../.githooks/pre-commit";\nconst other = "scripts/alpha.test.mjs";\n',
  "scripts/integrity.test.mjs": "",
  "scripts/lib/shared.mjs": "export const shared = 1;\n",
  "scripts/fixtures/beta.json": "{}\n",
  "scripts/unused.mjs": "",
  ".githooks/pre-commit": "node \"$root/scripts/lib/shared.mjs\"\nnode scripts/beta.mjs --staged || exit 1\n",
  "core/src/lib.rs": "",
};
const INTEGRITY_ONLY = ["scripts/integrity.test.mjs"];
const select = (paths, { tree = TREE, declared = {} } = {}) => selectNodeSuites(paths, { files: Object.keys(tree), read: (file) => tree[file], declared, integrity: INTEGRITY_ONLY });
const selected = (paths, options) => {
  const result = select(paths, options);
  assert.equal(result.mode, "selected", result.reason);
  return result.suites.filter((suite) => !INTEGRITY_ONLY.includes(suite));
};

test("a product change selects the integrity suites alone and names every skipped suite", () => {
  const result = select(["core/src/lib.rs", "src/App.tsx", "README.md"]);
  assert.equal(result.mode, "selected");
  assert.deepEqual(result.suites, INTEGRITY_ONLY);
  assert.deepEqual(result.skipped, ["scripts/alpha.test.mjs", "scripts/beta.test.mjs", "scripts/gamma.test.mjs"]);
  assert.deepEqual(result.because, { "scripts/integrity.test.mjs": ["integrity"] });
});

test("a script, its shared helper, a joined fixture path and a hook select every suite that reaches them", () => {
  assert.deepEqual(selected(["scripts/alpha.mjs"]), ["scripts/alpha.test.mjs"]);
  assert.deepEqual(selected(["scripts/lib/shared.mjs"]), ["scripts/alpha.test.mjs", "scripts/gamma.test.mjs"]);
  assert.deepEqual(selected(["scripts/fixtures/beta.json"]), ["scripts/beta.test.mjs"]);
  assert.deepEqual(selected(["scripts/beta.mjs"]), ["scripts/beta.test.mjs", "scripts/gamma.test.mjs"]);
  assert.deepEqual(selected([".githooks/pre-commit"]), ["scripts/gamma.test.mjs"]);
});

test("a suite named in a string is not a dependency", () => {
  assert.deepEqual(selected(["scripts/alpha.test.mjs"]), ["scripts/alpha.test.mjs"]);
});

test("a declared directory, file or suffix selects its suite inside and outside the product", () => {
  const declared = { "scripts/beta.test.mjs": [".github/ISSUE_TEMPLATE/", "core/src/lib.rs", "*.md"] };
  for (const file of [".github/ISSUE_TEMPLATE/new.yml", "core/src/lib.rs", "docs/a.md"]) assert.deepEqual(selected([file], { declared }), ["scripts/beta.test.mjs"], file);
  assert.deepEqual(selected(["core/src/read.rs"], { declared }), []);
});

test("a changed page selects the suites that read it", () => {
  const marker = "scripts/corpus-marker-sheets.test.mjs";
  const contract = "scripts/ci/pr-contract.test.mjs";
  const suitesFor = (page) => selectNodeSuites([page], { files: [marker, contract, page], read: () => "", integrity: [] }).suites;
  const pages = new Set(SHEETS.flatMap((sheet) => sheet.items).flatMap((item) => (item.doc ? [item.doc[0]] : [])));
  assert.ok(pages.size > 0);
  for (const page of pages) assert.deepEqual(suitesFor(page), [contract, marker], page);
  for (const page of ["README.md", "docs/ci.md"]) assert.deepEqual(suitesFor(page), [contract], page);
});

test("an unknown, deleted or unowned tooling path selects everything", () => {
  const all = Object.keys(TREE).filter((file) => file.endsWith(".test.mjs")).sort();
  for (const paths of [undefined, [], ["scripts/deleted.mjs"], ["scripts/unused.mjs"], ["brand-new/file.txt"], ["deny.toml"], ["core/src/lib.rs", "scripts/deleted.mjs"]]) {
    const result = select(paths);
    assert.equal(result.mode, "all", String(paths));
    assert.deepEqual(result.suites, all);
    assert.deepEqual(result.skipped, []);
  }
});

test("a deleted or renamed script selects everything although a declared folder covers it", () => {
  const declared = { "scripts/beta.test.mjs": ["scripts/lib/"] };
  assert.deepEqual(selected(["scripts/lib/shared.mjs"], { declared }), ["scripts/alpha.test.mjs", "scripts/beta.test.mjs", "scripts/gamma.test.mjs"]);
  const { "scripts/lib/shared.mjs": deleted, ...tree } = TREE;
  assert.equal(select(["scripts/lib/shared.mjs"], { tree, declared }).mode, "all");
  assert.equal(select(["scripts/lib/shared.mjs", "scripts/lib/moved.mjs"], { tree: { ...tree, "scripts/lib/moved.mjs": deleted }, declared }).mode, "all");
});

test("the registry, the workflows and the selector itself select everything", () => {
  for (const file of ["xtask/src/preflight/steps.rs", ".github/workflows/ci.yml", ".github/actions/setup-node/action.yml", "package.json", "rust-toolchain.toml", "scripts/ci/node-suites.mjs", "scripts/ci/node-suites-trace.mjs"]) {
    assert.equal(select([file]).mode, "all", file);
  }
});

test("an undeclared read is reported until the suite declares it", () => {
  const files = Object.keys(TREE);
  const inputs = suiteInputs(files, (file) => TREE[file]);
  const reads = ["scripts/alpha.mjs", "core/src/lib.rs", "core/src/lib.rs", "not/tracked.txt", ""];
  assert.deepEqual(undeclaredReads("scripts/alpha.test.mjs", reads, files, {}, [], inputs), ["core/src/lib.rs"]);
  assert.deepEqual(undeclaredReads("scripts/alpha.test.mjs", reads, files, { "scripts/alpha.test.mjs": ["core/"] }, [], inputs), []);
  assert.deepEqual(undeclaredReads("scripts/alpha.test.mjs", reads, files, {}, ["scripts/alpha.test.mjs"], inputs), []);
});

function repository(t, files) {
  const root = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "node-suites-test-")));
  t.after(() => fs.rmSync(root, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 }));
  const write = (name, source) => {
    fs.mkdirSync(path.dirname(path.join(root, name)), { recursive: true });
    fs.writeFileSync(path.join(root, name), source);
  };
  for (const name of ["node-suites.mjs", "node-suites-trace.mjs"]) write(`scripts/ci/${name}`, fs.readFileSync(path.join(import.meta.dirname, name), "utf8"));
  for (const [name, source] of Object.entries(files)) write(name, source);
  const git = (...args) => execFileSync("git", ["-c", "user.name=t", "-c", "user.email=t@example.invalid", ...args], { cwd: root, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
  git("init", "-q", "-b", "main");
  git("add", "-A");
  git("commit", "-qm", "base");
  const env = { ...process.env };
  delete env.NODE_TEST_CONTEXT;
  delete env.NODE_OPTIONS;
  const cli = (args, input = "") => spawnSync(process.execPath, [path.join(root, "scripts/ci/node-suites.mjs"), ...args], { cwd: root, encoding: "utf8", env, input });
  return { root, write, git, cli };
}

const passing = 'import { test } from "node:test";\nimport "./helper.mjs";\ntest("ok", () => {});\n';
const helper = { "scripts/helper.mjs": "export {};\n", "scripts/user.test.mjs": passing, "scripts/other.test.mjs": 'import { test } from "node:test";\ntest("ok", () => {});\n' };

test("a shared helper that breaks fails the selected run as it fails the full one", (t) => {
  const { write, cli } = repository(t, helper);
  write("scripts/helper.mjs", 'throw new Error("broken helper");\n');
  for (const [mode, ran] of [["selected", 1], ["all", 2]]) {
    const result = cli(["--run", mode, "--json", "--base", "main"]);
    assert.equal(result.status, 1, result.stderr);
    const report = JSON.parse(result.stdout);
    assert.equal(report.ran, ran);
    assert.deepEqual(report.failed, ["scripts/user.test.mjs"]);
    assert.deepEqual(report.misses, []);
  }
});

test("a full run names a failed suite that the selection left out, and a trace names the hidden read", (t) => {
  const hidden = 'import { test } from "node:test";\nimport assert from "node:assert/strict";\nimport fs from "node:fs";\ntest("reads", () => assert.equal(fs.readFileSync(["core", "limit.txt"].join("/"), "utf8"), "1"));\n';
  const { write, cli } = repository(t, { ...helper, "scripts/hidden.test.mjs": hidden, "core/limit.txt": "1" });
  const clean = cli(["--run", "all", "--trace"], "core/limit.txt\n");
  assert.equal(clean.status, 1, clean.stderr);
  assert.match(clean.stdout, /^UNDECLARED scripts\/hidden\.test\.mjs reads core\/limit\.txt$/m);
  assert.doesNotMatch(clean.stdout, /^MISS /m);
  write("core/limit.txt", "2");
  const missed = cli(["--run", "all"], "core/limit.txt\n");
  assert.equal(missed.status, 1, missed.stderr);
  assert.match(missed.stdout, /^MISS scripts\/hidden\.test\.mjs$/m);
});

test("--base sees committed, uncommitted, untracked, deleted and renamed paths", (t) => {
  const { root, write, git, cli } = repository(t, helper);
  const mode = () => JSON.parse(cli(["--base", "main", "--json"]).stdout);
  assert.equal(mode().mode, "all", "an empty diff");
  git("switch", "-qc", "work");
  write("core/new.rs", "");
  assert.deepEqual(mode().suites, []);
  write("scripts/helper.mjs", "export const changed = 1;\n");
  assert.deepEqual(mode().suites, ["scripts/user.test.mjs"]);
  git("commit", "-qam", "change");
  assert.deepEqual(mode().suites, ["scripts/user.test.mjs"]);
  git("mv", "scripts/helper.mjs", "scripts/renamed.mjs");
  assert.equal(mode().mode, "all");
  assert.ok(fs.existsSync(path.join(root, "scripts/renamed.mjs")));
});

test("bad arguments and an unknown base exit 2", (t) => {
  const { cli } = repository(t, helper);
  for (const args of [["--nope"], ["--run"], ["--run", "some"], ["--trace"], ["--base", "no-such-ref"]]) assert.equal(cli(args).status, 2, args.join(" "));
});

test("a prose run leaves out only audited non-readers of audited guides", () => {
  const [reader] = PROSE_NON_READERS;
  const selection = { suites: ["a.test.mjs", reader], skipped: ["b.test.mjs"] };
  assert.deepEqual(suitesToRun(selection, "prose", PROSE_GUIDES), ["a.test.mjs"]);
  for (const paths of [[], [...PROSE_GUIDES, "README.md"], ["docs/contributing/workflow.md"]]) {
    assert.deepEqual(suitesToRun(selection, "prose", paths), selection.suites);
  }
  assert.deepEqual(suitesToRun(selection, "selected", PROSE_GUIDES), selection.suites);
  assert.deepEqual(suitesToRun(selection, "all", PROSE_GUIDES), ["a.test.mjs", "b.test.mjs", reader]);
});
