import { test } from "node:test";
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import path from "node:path";
import { CORE_TEST_TARGETS, RUST_READ_DOCS, classify, toGithubOutput } from "./classify-changes.mjs";

const SCRIPT = path.resolve(import.meta.dirname, "classify-changes.mjs");
const REPO = path.resolve(import.meta.dirname, "../..");
const PRESENT = { exists: () => true };

const NOTHING_ELSE = [
  "docs_only",
  "release_fragments",
  "rust",
  "frontend",
  "mockdata",
  "core_regression",
  "agent_config",
  "workflows",
  "supply_chain",
  "msrv",
  "windows_package",
  "unknown_high_risk",
];

// Asserts every boolean field not named in `truthy` is false, so a test that
// forgets to check a field can't pass by accident.
function assertOnly(result, truthy) {
  for (const field of NOTHING_ELSE) {
    const expected = truthy.includes(field);
    assert.equal(result[field], expected, `expected ${field} to be ${expected}`);
  }
}

test("one allowlisted documentation file is docs_only and nothing else", () => {
  const result = classify(["docs/ci.md"]);
  assertOnly(result, ["docs_only"]);
  assert.deepEqual(result.rust_packages, []);
});

test("a doc that a Rust test or preflight step reads runs the Rust job", () => {
  for (const doc of RUST_READ_DOCS) {
    const result = classify([doc]);
    assert.equal(result.rust, true, doc);
    assert.equal(result.docs_only, true, doc);
  }
  assert.equal(classify(["docs/reference/formats/tabular/parquet-arrow.md"]).rust, false);
});

test("every doc the preflight lists a Rust reader for runs the Rust job", () => {
  const source = readFileSync(path.join(REPO, "xtask/src/preflight/diff_skip.rs"), "utf8");
  const list = source.match(/const DOC_READERS: [^=]*= &\[([\s\S]*?)\n\];/)[1];
  const docs = [...list.matchAll(/"([^"]+)"/g)].map((match) => match[1]);
  assert.ok(docs.length >= 10, docs.join());
  assert.deepEqual(docs.filter((doc) => !classify([doc]).rust), []);
});

test("every repository doc an xtask or desktop source opens by path runs the Rust job", () => {
  const read = new Set();
  for (const crate of ["xtask", "src-tauri"]) {
    for (const file of readdirSync(path.join(REPO, crate), { recursive: true })) {
      if (!file.endsWith(".rs") || /^(target|gen)[\\/]/.test(file)) continue;
      const source = readFileSync(path.join(REPO, crate, file), "utf8");
      for (const match of source.matchAll(/"(?:\.\.\/)+((?:docs\/[\w./-]+|[A-Z][A-Z-]+)\.md)"/g)) read.add(match[1]);
    }
  }
  assert.ok(read.size >= 5, [...read].join());
  assert.deepEqual([...read].filter((doc) => existsSync(path.join(REPO, doc)) && !classify([doc]).rust), []);
});

test("a deleted or renamed document runs the Rust job and stays prose", () => {
  for (const gone of ["docs/engineering/no-such-doc.md", "docs/changes/issue-0.md"]) {
    const result = classify([gone]);
    assert.equal(result.rust, true, gone);
    assert.equal(result.docs_only, true, gone);
  }
  assert.equal(classify(["docs/engineering/releases.md", "docs/engineering/no-such-doc.md"]).rust, true);
  assert.equal(classify(["docs/engineering/releases.md"]).rust, false);
});

test("mixed docs and source is not docs_only", () => {
  const result = classify(["docs/ci.md", "core/src/convert.rs"]);
  assertOnly(result, ["rust", "core_regression"]);
  // core's reverse-dependency closure (section 6.3), plus xtask forced in,
  // rendered as the actual Cargo [package] names (not directory paths).
  assert.deepEqual(result.rust_packages, ["iqleb-addon-author", "iqleb-core", "iqleb-cli", "iqleb", "xtask", "iqleb-bench"]);
});

test("a root .txt file is prose; a committed dataset .txt is not", () => {
  assertOnly(classify(["NOTICE.txt"], PRESENT), ["docs_only"]);

  const dataset = classify(["data/test_datasets/sample/txt/customers_sample.txt"]);
  assertOnly(dataset, ["rust", "mockdata", "core_regression"]);
  // Not a WORKSPACE_MEMBERS prefix, so without rustPackageFor's special case
  // this would fall back to the full 8-package workspace instead of core's
  // own closure — the gap section 6.3's own dataset-smoke example exposed.
  assert.deepEqual(dataset.rust_packages, ["iqleb-addon-author", "iqleb-core", "iqleb-cli", "iqleb", "xtask", "iqleb-bench"]);
  assert.deepEqual(dataset.test_targets, []);
});

test(".plan inside the declared plan root is prose; elsewhere it is unrecognized", () => {
  assertOnly(classify(["docs/plans/rewrite.plan"], PRESENT), ["docs_only"]);

  const unknown = classify(["notes/rewrite.plan"]);
  assertOnly(unknown, ["rust", "unknown_high_risk"]);
});

test("a release fragment is its own route, still docs_only", () => {
  const result = classify(["docs/changes/sec-99.md"], PRESENT);
  assertOnly(result, ["docs_only", "release_fragments"]);
});

test("the release-fragment README is prose, not a fragment", () => {
  assertOnly(classify(["docs/changes/README.md"]), ["docs_only"]);
});

test("frontend test/config/smoke inputs route to frontend", () => {
  for (const path of ["vitest.config.ts", "pnpm-workspace.yaml", "scripts/gui-smoke.mjs"]) {
    const result = classify([path]);
    assertOnly(result, ["rust", "frontend"]);
  }
});

test("Python source, test, and lockfile changes route to mockdata only", () => {
  for (const path of [
    "tools/mockdata/mockdata/generators.py",
    "tools/mockdata/tests/test_generators.py",
    "tools/mockdata/uv.lock",
  ]) {
    assertOnly(classify([path]), ["mockdata"]);
  }
});

test("each Rust workspace member is classified with the right package closure", () => {
  // Expected rust_packages is the touched package's reverse-dependency
  // closure (section 6.3) plus xtask always forced in, in WORKSPACE_MEMBERS
  // order — not just the touched package itself — rendered as actual Cargo
  // [package] names (the `-p` flag value), not directory paths.
  const cases = [
    ["addons/src/store.rs", ["iqleb-addons", "iqleb-addon-runner", "iqleb-addon-author", "iqleb-core", "iqleb-cli", "iqleb", "xtask", "iqleb-bench"], false],
    ["addon-runner/src/job.rs", ["iqleb-addon-runner", "iqleb-addon-author", "iqleb-core", "iqleb-cli", "iqleb", "xtask", "iqleb-bench"], false],
    [
      "core-formats/src/lib.rs",
      ["iqleb-formats", "iqleb-addons", "iqleb-addon-runner", "iqleb-addon-author", "iqleb-core", "iqleb-cli", "iqleb-shell-ext", "iqleb", "xtask", "iqleb-bench"],
      true,
    ],
    ["core/src/convert.rs", ["iqleb-addon-author", "iqleb-core", "iqleb-cli", "iqleb", "xtask", "iqleb-bench"], false],
    ["cli/src/lib.rs", ["iqleb-cli", "xtask"], false],
    ["src-tauri/src/lib.rs", ["iqleb", "xtask"], false],
    [
      "src-tauri/shell-ext/src/lib.rs",
      ["iqleb-shell-ext", "iqleb", "xtask"],
      true,
    ],
    ["xtask/src/main.rs", ["xtask"], true],
    ["bench/benches/convert.rs", ["xtask", "iqleb-bench"], false],
    [
      "iqleb-image/src/lib.rs",
      ["iqleb-addon-author", "iqleb-core", "iqleb-cli", "iqleb", "xtask", "iqleb-bench", "iqleb-image"],
      false,
    ],
  ];
  for (const [path, packages, expectWindowsPackage] of cases) {
    const result = classify([path]);
    assert.equal(result.rust, true, `${path} should set rust`);
    assert.deepEqual(result.rust_packages, packages, `${path} should map to ${packages}`);
    assert.equal(
      result.windows_package,
      expectWindowsPackage,
      `${path} windows_package should be ${expectWindowsPackage}`,
    );
  }
});

test("a leaf-adjacent package change narrows away unrelated heavy crates", () => {
  // bench has no reverse dependents, so touching only it must not drag in
  // core, cli, core-formats, or src-tauri — the actual point of section 6.3.
  const result = classify(["bench/benches/convert.rs"]);
  assert.deepEqual(result.rust_packages, ["xtask", "iqleb-bench"]);
});

test("an unattributed rust-relevant path disables narrowing entirely", () => {
  // .github/** is never a workspace-member path, so rustPackageFor can't
  // attribute it — narrowing would silently stop checking whatever it
  // affects, so the whole diff falls back to the full workspace.
  const workflowOnly = classify([".github/workflows/ci.yml"]);
  assert.deepEqual(
    workflowOnly.rust_packages,
    ["iqleb-formats", "iqleb-addons", "iqleb-addon-runner", "iqleb-addon-author", "iqleb-core", "iqleb-cli", "iqleb-shell-ext", "iqleb", "xtask", "iqleb-bench", "iqleb-image"],
  );

  // The same fallback applies even when the rest of the diff is otherwise
  // narrowly attributable — one unmapped path is enough to widen the whole
  // result, not just contribute nothing of its own.
  const mixedWithUnmapped = classify(["bench/benches/convert.rs", "scripts/linux/install.sh"]);
  assert.deepEqual(
    mixedWithUnmapped.rust_packages,
    ["iqleb-formats", "iqleb-addons", "iqleb-addon-runner", "iqleb-addon-author", "iqleb-core", "iqleb-cli", "iqleb-shell-ext", "iqleb", "xtask", "iqleb-bench", "iqleb-image"],
  );
});

test("each core-regression path sets core_regression, and only a core/tests source narrows test_targets", () => {
  const cases = [
    ["core/src/read/csv.rs", []],
    ["core/src/read/csv/strict.rs", []],
    ["core/src/write/csv.rs", []],
    ["core/src/image.rs", []],
    ["core/tests/generated_datasets.rs", ["integration"]],
    ["core/tests/generated_decimals.rs", ["integration"]],
    ["core/tests/malformed_inputs.rs", ["integration"]],
    ["core/tests/malformed_inputs/fuzz_seeds.rs", []],
    ["core/tests/parquet_fixtures.rs", ["integration_columnar"]],
    ["core/tests/roundtrip_props.rs", ["roundtrip_props"]],
    ["core/tests/roundtrip_props/harness.rs", ["roundtrip_props"]],
    ["core/fuzz/corpus/csv_infer/duplicate_columns", []],
    ["core/fuzz/fuzz_targets/parquet_read.rs", []],
    ["scripts/fixtures/gen_parquet.py", []],
    ["core/tests/fixtures/parquet-matrix/manifest.json", []],
  ];
  for (const [path, targets] of cases) {
    const result = classify([path]);
    assert.equal(result.core_regression, true, `${path} should set core_regression`);
    assert.deepEqual(result.test_targets, targets, `${path} should select test targets ${targets}`);
  }
});

test("core/tests sources narrow test_targets to the sorted union of the targets that compile them", () => {
  assert.deepEqual(classify(["core/tests/json_late_keys.rs"]).test_targets, ["integration_text"]);
  assert.deepEqual(classify(["core/tests/json_late_keys/late_keys.rs"]).test_targets, []);
  assert.deepEqual(classify(["core/tests/csv_missing_markers.rs", "core/tests/json.rs"]).test_targets, ["csv_missing_markers", "integration_text"]);
  assert.deepEqual(classify(["core/tests/json.rs", "core/tests/common/mod.rs"]).test_targets, []);
  assert.deepEqual(classify(["core/tests/audio_formats/mod.rs"]).test_targets, []);
  assert.deepEqual(classify(["core/tests/count_wording.rs", "core/tests/parquet_fixtures.rs"]).test_targets, ["integration", "integration_columnar"]);
  assert.deepEqual(classify(["core/tests/sqlite_values/real_values.rs"]).test_targets, []);
  assert.deepEqual(classify(["core/tests/sqlite_database_files/hot_journal.rs"]).test_targets, ["sqlite_database_files"]);
});

test("a shared conversion-contract file runs every core test target", () => {
  for (const path of ["core/src/inspect.rs", "core/src/types.rs", "core/src/lib.rs", "core/src/format.rs", "core/src/format/codec.rs"]) {
    assert.deepEqual(classify([path]).test_targets, []);
  }
});

test("scripts/fixtures routes to core_regression, not frontend", () => {
  // Its only consumers are the Parquet matrix generator/validator scripts —
  // this used to be misclassified as frontend input (pnpm/vitest never read
  // Python files).
  const result = classify(["scripts/fixtures/validate_parquet_dict.py"]);
  assertOnly(result, ["rust", "core_regression"]);
});

function coreTestTargets() {
  const manifest = readFileSync(path.join(REPO, "core/Cargo.toml"), "utf8");
  const targets = [...manifest.matchAll(/^\[\[test\]\]\r?\nname = "(.+)"\r?\npath = "(.+)"\r?$/gm)].map(([, name, file]) => ({
    name,
    file: `core/${file}`,
  }));
  assert.equal(targets.length, manifest.match(/^\[\[test\]\]/gm).length, "every [[test]] in core/Cargo.toml opens with name then path");
  return targets;
}

test("CORE_TEST_TARGETS matches the [[test]] names in core/Cargo.toml", () => {
  assert.deepEqual([...CORE_TEST_TARGETS].sort(), coreTestTargets().map(({ name }) => name).sort());
});

function compiledBy() {
  const compilers = new Map();
  for (const { name, file } of coreTestTargets()) {
    const pending = [file];
    const seen = new Set();
    while (pending.length > 0) {
      const current = pending.pop();
      if (seen.has(current)) continue;
      seen.add(current);
      compilers.set(current, [...(compilers.get(current) ?? []), name]);
      if (!current.endsWith(".rs")) continue;
      const dir = path.posix.dirname(current);
      const source = readFileSync(path.join(REPO, current), "utf8");
      for (const [, explicit, module] of source.matchAll(/(?:#\[path = "([^"]+)"\]\s*(?:#\[[^\]]*\]\s*)*)?(?:pub(?:\([^)]*\))? )?mod (\w+);/g)) {
        const implicit = existsSync(path.join(REPO, dir, `${module}.rs`)) ? `${module}.rs` : `${module}/mod.rs`;
        pending.push(path.posix.normalize(`${dir}/${explicit ?? implicit}`));
      }
      for (const [, included] of source.matchAll(/include(?:_str|_bytes)?!\("([^"]+)"\)/g)) {
        pending.push(path.posix.normalize(`${dir}/${included}`));
      }
    }
  }
  return compilers;
}

function coreTargetsRun(paths) {
  const result = classify(paths, PRESENT);
  if (!result.rust_packages.includes("iqleb-core")) return [];
  return result.test_targets.length > 0 ? result.test_targets : coreTestTargets().map(({ name }) => name);
}

test("JSON, conversion and text-parallel changes run the suites that guard them", () => {
  const compilers = compiledBy();
  const cases = [
    ["core/src/read/json.rs", ["json_framing", "json_late_keys", "json_float_precision", "release_warnings"]],
    ["core/src/convert.rs", ["atomic_output/mod", "teardown", "verify", "release_warnings"]],
    ["core/src/read/text_parallel.rs", ["text_parallel_e2e_bom", "text_parallel_e2e_delimited", "text_parallel_e2e_failures", "text_parallel_e2e_jsonl", "text_parallel_e2e_late_widening", "text_parallel_e2e_markers", "release_warnings"]],
  ];
  for (const [changed, suites] of cases) {
    const run = coreTargetsRun([changed]);
    for (const suite of suites) {
      const targets = compilers.get(`core/tests/${suite}.rs`);
      assert.ok(targets?.every((target) => run.includes(target)), `${changed} runs ${run}, which skips ${suite}`);
    }
  }
});

test("adding a dependency, toolchain, workflow or any other path never narrows the core test targets a diff runs", () => {
  const sample = [
    "core/src/read/json.rs",
    "core/src/convert.rs",
    "core/tests/json.rs",
    "core/tests/json_late_keys.rs",
    "core/tests/roundtrip_props.rs",
    "core/tests/roundtrip_props/harness.rs",
    "core/tests/common/mod.rs",
    "core/tests/fixtures/people.csv",
    "core/fuzz/corpus/json_read/seed",
    "data/test_datasets/sample/manifest.json",
    "scripts/fixtures/gen_parquet.py",
    "Cargo.toml",
    "Cargo.lock",
    "core/Cargo.toml",
    "rust-toolchain.toml",
    ".cargo/config.toml",
    "deny.toml",
    ".github/workflows/ci.yml",
    ".github/actions/setup-rust/action.yml",
    "core-formats/src/lib.rs",
    "iqleb-image/src/lib.rs",
    "iqleb-image/tests/support/tiff_fixtures.rs",
    "cli/src/lib.rs",
    "src/App.tsx",
    "tools/mockdata/uv.lock",
    "docs/ci.md",
    "docs/changes/issue-343.md",
    "some/new/top-level/file.xyz",
  ];
  for (const base of sample) {
    const before = coreTargetsRun([base]);
    for (const added of sample) {
      const after = coreTargetsRun([base, added]);
      const dropped = before.filter((target) => !after.includes(target));
      assert.deepEqual(dropped, [], `adding ${added} to ${base} stops running ${dropped}`);
    }
  }
});

test("a change under core/src or core/tests selects only real test targets, and every target that compiles or reads it", () => {
  const names = coreTestTargets().map(({ name }) => name);
  const compilers = compiledBy();
  assert.ok(names.includes("integration") && compilers.has("core/tests/json_framing.rs"));
  const files = ["core/src", "core/tests"].flatMap((dir) =>
    readdirSync(path.join(REPO, dir), { recursive: true }).map((file) => `${dir}/${file.split(path.sep).join("/")}`),
  );
  for (const file of new Set([...files, ...compilers.keys()])) {
    const selected = classify([file]).test_targets;
    assert.deepEqual(
      selected.filter((target) => !names.includes(target)),
      [],
      `${file} selects a test target core/Cargo.toml does not declare`,
    );
    if (selected.length > 0) {
      assert.deepEqual(
        (compilers.get(file) ?? names).filter((target) => !selected.includes(target)),
        [],
        `${file} selects ${selected}, which skips a target that compiles or reads it`,
      );
    }
  }
});

test("test_targets is printed as [] for every core target and as the sorted list otherwise", () => {
  assert.match(toGithubOutput(classify(["core/src/read/json.rs", "Cargo.lock"])), /^test_targets=\[\]$/m);
  assert.match(
    toGithubOutput(classify(["core/tests/json.rs", "core/tests/csv_missing_markers.rs"])),
    /^test_targets=\["csv_missing_markers","integration_text"\]$/m,
  );
});

test("a Markdown fixture or any other non-test path beside a core/tests source still runs every core test target", () => {
  for (const other of [
    "core/tests/fixtures/markdown/unicode-rtl.md",
    "docs/ci.md",
    "docs/changes/issue-343.md",
    "tools/mockdata/uv.lock",
  ]) {
    assert.deepEqual(classify(["core/tests/json_late_keys.rs", other]).test_targets, [], `${other} narrows the core test run`);
  }
});

test("Windows shell/sparse-package inputs route to windows_package", () => {
  for (const path of ["src-tauri/shell-ext/src/lib.rs", "src-tauri/icons/icon.png"]) {
    const result = classify([path]);
    assertOnly(result, ["rust", "windows_package"]);
  }
});

test("each agent harness and the shared .agents tree route to agent_config", () => {
  for (const path of [
    ".claude/settings.json",
    ".codex/config.toml",
    ".agents/skills/task/SKILL.md",
    "scripts/agent-hooks/guard-files.mjs",
    "AGENTS.md",
    "core/AGENTS.md",
  ]) {
    const result = classify([path]);
    assertOnly(result, ["rust", "agent_config"]);
  }
});

test("a workflow or composite action re-enables the broad routes", () => {
  for (const path of [".github/workflows/ci.yml", ".github/actions/setup-rust/action.yml"]) {
    const result = classify([path]);
    assertOnly(result, ["rust", "frontend", "windows_package", "workflows", "supply_chain", "msrv"]);
  }
});

test("manifest, lockfile, toolchain, and deny.toml route as documented", () => {
  // Root Cargo.toml/Cargo.lock also set windows_package: the sparse-package
  // job has always gated on them too (docs/ci.md's windows_package section),
  // since a workspace-wide dependency change can move what xtask packages.
  assertOnly(classify(["Cargo.toml"]), ["rust", "supply_chain", "msrv", "windows_package"]);
  assertOnly(classify(["Cargo.lock"]), ["rust", "supply_chain", "msrv", "windows_package"]);
  assertOnly(classify(["core/Cargo.toml"]), ["rust", "supply_chain", "msrv"]);
  assertOnly(classify(["rust-toolchain.toml"]), ["rust", "msrv"]);
  assertOnly(classify(["deny.toml"]), ["rust", "supply_chain"]);
});

test("root Cargo.toml/Cargo.lock mark every workspace member as affected", () => {
  const result = classify(["Cargo.toml"]);
  assert.deepEqual(
    result.rust_packages,
    ["iqleb-formats", "iqleb-addons", "iqleb-addon-runner", "iqleb-addon-author", "iqleb-core", "iqleb-cli", "iqleb-shell-ext", "iqleb", "xtask", "iqleb-bench", "iqleb-image"],
  );
});

test("the release workflow routes to the broad routes", () => {
  const result = classify([".github/workflows/release.yml"]);
  assertOnly(result, [
    "rust",
    "frontend",
    "windows_package",
    "workflows",
    "supply_chain",
    "msrv",
  ]);
});

test("an unrecognized path is flagged unknown_high_risk and takes the safe rust route", () => {
  const result = classify(["some/new/top-level/file.xyz"]);
  assertOnly(result, ["rust", "unknown_high_risk"]);
});

test("an empty path list (no base SHA, not a PR, failed diff, or a genuinely empty diff) fails open", () => {
  const result = classify([]);
  for (const field of NOTHING_ELSE) {
    if (field === "docs_only" || field === "release_fragments") {
      assert.equal(result[field], false, `${field} should stay false on fail-open`);
    } else {
      assert.equal(result[field], true, `${field} should be true on fail-open`);
    }
  }
  assert.deepEqual(
    result.rust_packages,
    ["iqleb-formats", "iqleb-addons", "iqleb-addon-runner", "iqleb-addon-author", "iqleb-core", "iqleb-cli", "iqleb-shell-ext", "iqleb", "xtask", "iqleb-bench", "iqleb-image"],
  );
  // [] means "no narrowing" here too — the broad, unnarrowed core route.
  assert.deepEqual(result.test_targets, []);
});

test("a draft PR narrows runners to ubuntu-only; a ready PR gets all three", () => {
  assert.deepEqual(classify(["core/src/convert.rs"], { draft: true }).runners, ["ubuntu-latest"]);
  assert.deepEqual(classify(["core/src/convert.rs"], { draft: false }).runners, [
    "ubuntu-latest",
    "windows-latest",
    "macos-latest",
  ]);
  assert.deepEqual(classify([], { draft: true }).runners, ["ubuntu-latest"]);
});

test("a mixed docs-and-fragment PR is still docs_only with no product routes", () => {
  const result = classify(["docs/ci.md", "docs/changes/sec-99.md"], PRESENT);
  assertOnly(result, ["docs_only", "release_fragments"]);
});

function runWithOpenStdin(args, writeStdin) {
  return new Promise((resolve) => {
    const child = spawn(process.execPath, [SCRIPT, ...args]);
    let stdout = "";
    let stderr = "";
    let timedOut = false;
    const watchdog = setTimeout(() => {
      timedOut = true;
      child.kill();
    }, 10_000);

    child.stdout.setEncoding("utf8");
    child.stderr.setEncoding("utf8");
    child.stdout.on("data", (chunk) => (stdout += chunk));
    child.stderr.on("data", (chunk) => (stderr += chunk));
    child.on("close", (status, signal) => {
      clearTimeout(watchdog);
      resolve({ status, signal, stdout, stderr, timedOut });
    });
    writeStdin?.(child.stdin);
  });
}

test("an idle stdin pipe that never ends fails with an actionable error instead of hanging", async () => {
  const result = await runWithOpenStdin(["--format", "json"]);
  assert.equal(result.timedOut, false);
  assert.equal(result.signal, null);
  assert.equal(result.status, 1);
  assert.equal(result.stdout, "");
  assert.match(result.stderr, /stdin read timed out after 5 seconds/);
  assert.match(result.stderr, /pipe in the changed paths, one per line, from a command that exits/);
});

test("paths on a stdin pipe that never ends are rejected instead of classified as a partial list", async () => {
  const result = await runWithOpenStdin(["--field", "docs_only"], (stdin) => stdin.write("docs/ci.md\n"));
  assert.equal(result.timedOut, false);
  assert.equal(result.signal, null);
  assert.equal(result.status, 1);
  assert.equal(result.stdout, "");
  assert.match(result.stderr, /stdin read timed out/);
});

test("a stdin pipe that ends after a one-second pause is read in full and classified", async () => {
  const result = await runWithOpenStdin(["--field", "docs_only"], (stdin) => {
    stdin.write("docs/");
    setTimeout(() => stdin.end("ci.md\n"), 1_000);
  });
  assert.equal(result.timedOut, false);
  assert.equal(result.signal, null);
  assert.equal(result.status, 0, result.stderr);
  assert.equal(result.stdout.trim(), "true");
});

test("a Markdown test fixture is a Rust input, not prose", () => {
  assertOnly(classify(["core/tests/fixtures/markdown/unicode-rtl.md"]), ["rust", "core_regression"]);
});

test("the sample corpus routes to mockdata as well as rust", () => {
  const result = classify(["data/test_datasets/sample/csv/customers_sample.csv"]);
  assertOnly(result, ["rust", "mockdata", "core_regression"]);
});

test("the gui-smoke browser finder and its test route to frontend", () => {
  assertOnly(classify(["scripts/gui-smoke-chrome.mjs"]), ["rust", "frontend"]);
  assertOnly(classify(["scripts/gui-smoke-chrome.test.mjs"]), ["rust", "frontend"]);
});

test("the gui-smoke cleanup helper routes to frontend", () => {
  assertOnly(classify(["scripts/gui-smoke-cleanup.mjs"]), ["rust", "frontend"]);
  assertOnly(classify(["scripts/gui-smoke-cleanup.test.mjs"]), ["rust", "frontend"]);
});

test("every other file the browser check loads routes to frontend", () => {
  for (const path of ["scripts/gui-smoke-wait.mjs", "scripts/gui-smoke-matrix.mjs", "scripts/e2e/checks.mjs"]) {
    assertOnly(classify([path]), ["rust", "frontend"]);
  }
});

test("the root third-party notices route to frontend", () => {
  assertOnly(classify(["THIRD-PARTY-NOTICES.md"]), ["docs_only", "rust", "frontend"]);
});

test("the png-diff helper and its test route to frontend", () => {
  assertOnly(classify(["scripts/png-diff.mjs"]), ["rust", "frontend"]);
  assertOnly(classify(["scripts/png-diff.test.mjs"]), ["rust", "frontend"]);
});
