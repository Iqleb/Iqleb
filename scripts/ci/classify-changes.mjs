#!/usr/bin/env node
// Classifies pull-request diffs into execution routes for CI and local preflight.
import { existsSync, readFileSync } from "node:fs";
import { join, toNamespacedPath } from "node:path";
import { pathToFileURL } from "node:url";

const WORKSPACE_MEMBERS = [
  "core-formats",
  "addons",
  "addon-runner",
  "addon-author",
  "core",
  "cli",
  "src-tauri/shell-ext",
  "src-tauri",
  "xtask",
  "bench",
  "iqleb-image",
];

// Maps workspace directory path to Cargo package name.
const CARGO_PACKAGE_NAME = {
  "core-formats": "iqleb-formats",
  addons: "iqleb-addons",
  "addon-runner": "iqleb-addon-runner",
  "addon-author": "iqleb-addon-author",
  core: "iqleb-core",
  cli: "iqleb-cli",
  "src-tauri/shell-ext": "iqleb-shell-ext",
  "src-tauri": "iqleb",
  xtask: "xtask",
  bench: "iqleb-bench",
  "iqleb-image": "iqleb-image",
};

function isUnder(p, dir) {
  return p === dir || p.startsWith(`${dir}/`);
}

function basename(p) {
  const i = p.lastIndexOf("/");
  return i === -1 ? p : p.slice(i + 1);
}

// Paths that are never classified as documentation-only.
function isNeverDocs(p) {
  const name = basename(p);
  return (
    isUnder(p, ".github") ||
    isUnder(p, ".agents") ||
    isUnder(p, ".claude") ||
    isUnder(p, ".codex") ||
    isUnder(p, "scripts/agent-hooks") ||
    (isUnder(p, "docs/changes") && p !== "docs/changes/README.md") ||
    isUnder(p, "data/test_datasets") ||
    isUnder(p, "core/tests/fixtures") ||
    isUnder(p, "core/fuzz") ||
    isManifestOrToolchain(p) ||
    p === "src/formats.generated.ts" ||
    p === "website/data/formats.json" ||
    name === "AGENTS.md" ||
    name === "CLAUDE.md"
  );
}

function isManifestOrToolchain(p) {
  return (
    p === "Cargo.toml" ||
    p === "Cargo.lock" ||
    p.endsWith("/Cargo.toml") ||
    p === "rust-toolchain.toml" ||
    isUnder(p, ".cargo") ||
    p === "package.json" ||
    p === "pnpm-lock.yaml" ||
    p === "pnpm-workspace.yaml" ||
    p === "deny.toml" ||
    (basename(p).startsWith("tsconfig") && p.endsWith(".json")) ||
    basename(p).startsWith("vite.config.")
  );
}

export function isReleaseFragment(p) {
  return isUnder(p, "docs/changes") && p.endsWith(".md") && basename(p) !== "README.md";
}

export function isPlainDoc(p) {
  if (isNeverDocs(p)) return false;
  if (isUnder(p, "docs")) return true;
  const name = basename(p);
  if (["README.md", "CONTRIBUTING.md", "ROADMAP.md", "SECURITY.md"].includes(name)) return true;
  if (name === "LICENSE" || name.startsWith("LICENSE")) return true;
  if (p === ".gitignore") return true;
  if (p.endsWith(".md")) return true;
  if (p.endsWith(".txt") && !p.includes("/")) return true;
  if (isUnder(p, "docs/plans") && p.endsWith(".plan")) return true;
  return false;
}

function isMockdataPackage(p) {
  return isUnder(p, "tools/mockdata");
}

function isMockdata(p) {
  return isMockdataPackage(p) || isUnder(p, "data/test_datasets");
}

function isWindowsPackageInput(p) {
  return (
    isUnder(p, "xtask") ||
    isUnder(p, "core-formats") ||
    isUnder(p, "src-tauri/shell-ext") ||
    isUnder(p, "src-tauri/icons") ||
    p === "Cargo.toml" ||
    p === "Cargo.lock"
  );
}

export const RUST_READ_DOCS = [
  "CONTRIBUTING.md",
  "LICENSE",
  "README.md",
  "THIRD-PARTY-NOTICES.md",
  "docs/architecture/library-api-surface.tsv",
  "docs/architecture/notes.md",
  "docs/ci/gates.md",
  "docs/contributing/workflow.md",
  "docs/engineering/benchmark-methodology/corpus-and-workloads.md",
  "docs/engineering/benchmark-methodology/schema-and-gates.md",
  "docs/engineering/dependency-policy.md",
  "docs/engineering/foreign-detail-sites.md",
  "docs/legal/bundled-notices.md",
  "docs/platform/linux/04-registered-extensions-and-their-targets.md",
  "docs/platform/windows-context-menu/1-registered-extensions-and-their-targets.md",
  "docs/reference/beta-routes.md",
  "docs/reference/cli.md",
  "docs/reference/formats/documents.md",
  "docs/reference/formats/images.md",
  "docs/reference/formats/tabular.md",
  "docs/reference/formats/video.md",
  "docs/reference/notes.md",
];

export const PAGE_TEST_READS = [
  "DESIGN.md",
  "core-formats/src/subtitle.rs",
  "core/src/font/",
  "core/src/model/",
  "core/src/rich_content/model/presentation.rs",
  "core/src/rich_content/pptx/inspection.rs",
  "core/src/rich_content/reasons/",
  "core/src/subtitle/",
  "core/src/video/error.rs",
  "docs/design/",
];

export function isReadByPageTest(p) {
  return PAGE_TEST_READS.some((prefix) => p.startsWith(prefix));
}

function isFrontendInput(p) {
  return (
    isReadByPageTest(p) ||
    isUnder(p, "src") ||
    isUnder(p, "public") ||
    p === "THIRD-PARTY-NOTICES.md" ||
    p === "package.json" ||
    p === "pnpm-lock.yaml" ||
    p === "pnpm-workspace.yaml" ||
    p === "vitest.config.ts" ||
    p.startsWith("scripts/gui-smoke") ||
    p.startsWith("scripts/png-diff") ||
    p === "scripts/e2e/checks.mjs" ||
    p === "index.html" ||
    (basename(p).startsWith("tsconfig") && p.endsWith(".json")) ||
    basename(p).startsWith("vite.config.")
  );
}

function isSupplyChainInput(p) {
  return p === "deny.toml" || p === "Cargo.toml" || p === "Cargo.lock" || p.endsWith("/Cargo.toml");
}

// Compiler floor and toolchain inputs.
function isMsrvInput(p) {
  return (
    p === "Cargo.toml" ||
    p.endsWith("/Cargo.toml") ||
    p === "Cargo.lock" ||
    p === "rust-toolchain.toml" ||
    isUnder(p, ".cargo")
  );
}

function isAgentConfigInput(p) {
  const name = basename(p);
  return (
    isUnder(p, ".agents") ||
    isUnder(p, ".claude") ||
    isUnder(p, ".codex") ||
    isUnder(p, "scripts/agent-hooks") ||
    name === "AGENTS.md" ||
    name === "CLAUDE.md"
  );
}

function isCoreRegressionInput(p) {
  return (
    isUnder(p, "core/src") ||
    isUnder(p, "core/tests") ||
    isUnder(p, "core/fuzz") ||
    isUnder(p, "data/test_datasets") ||
    isUnder(p, "scripts/fixtures")
  );
}

function isWorkflowsInput(p) {
  return isUnder(p, ".github");
}

function rustPackageFor(p) {
  if (p === "Cargo.toml" || p === "Cargo.lock") return [...WORKSPACE_MEMBERS];
  if (isUnder(p, "data/test_datasets") || isUnder(p, "scripts/fixtures")) return ["core"];
  const hit = WORKSPACE_MEMBERS.find((member) => isUnder(p, member));
  return hit ? [hit] : [];
}

// Reverse-dependency closure for affected packages.
const DIRECT_DEPENDENTS = {
  addons: ["addon-runner", "core", "cli"],
  "addon-runner": ["core"],
  "addon-author": [],
  "core-formats": ["addons", "core", "src-tauri/shell-ext", "src-tauri", "xtask"],
  "iqleb-image": ["core", "cli"],
  core: ["addon-author", "cli", "src-tauri", "bench"],
  cli: ["xtask"],
  "src-tauri/shell-ext": ["src-tauri", "xtask"],
  "src-tauri": [],
  bench: [],
  xtask: [],
};

function withReverseDependents(packages) {
  const closure = new Set(packages);
  const queue = [...packages];
  while (queue.length > 0) {
    for (const dependent of DIRECT_DEPENDENTS[queue.pop()] ?? []) {
      if (!closure.has(dependent)) {
        closure.add(dependent);
        queue.push(dependent);
      }
    }
  }
  return closure;
}

const CONVERT_MODULES = [
  "document_errors",
  "documents",
  "image",
  "options",
  "output_path",
  "pipeline",
  "temp_output",
].map((name) => `core/src/convert/${name}.rs`);

export const CORE_TEST_TARGETS = [
  "archive_work",
  "arrow_ipc_dictionary_charge",
  "arrow_ipc_footer_work",
  "arrow_ipc_schema_charge",
  "audio_caf_au_memory",
  "audio_ogg_vorbis_memory",
  "cancellation_cleanup",
  "claim_sweep",
  "csv_column_types",
  "csv_header_columns_budget",
  "csv_header_columns_memory",
  "csv_header_names_memory",
  "csv_header_names_writer_copies",
  "csv_late_recovery_parallel",
  "csv_missing_markers",
  "csv_timestamp_range_parallel",
  "diagnostic_reason_serialization",
  "font_memory",
  "geodata_folder_memory",
  "model_range_memory",
  "pdf_extent_memory",
  "xlsx_stream_family",
  "xlsx_split_peak",
  "xlsx_stream_peak",
  "fuzz_conversions",
  "independent_readers",
  "deterministic_outputs",
  "integration",
  "integration_archives",
  "integration_columnar",
  "integration_documents",
  "integration_markup",
  "integration_media",
  "integration_spreadsheets",
  "integration_text",
  "json_nested_list_release",
  "jsonl_crlf_record_limit",
  "jsonl_wide_parallel",
  "inspect_parity",
  "large_smoke",
  "legacy_batch_admission",
  "legacy_bytes_held",
  "library_api_caller",
  "long_row_memory",
  "ods_reader_budget",
  "ods_reader_budget_memory",
  "ods_repeated_text_memory",
  "xlsb_reader_peak",
  "ods_write_memory",
  "orc_length_scan_charge",
  "orc_stripe_stream_charge",
  "parquet_page_buffers_charge_peak",
  "parquet_reader_row_charge_peak",
  "parquet_streaming_memory",
  "pdf_shared_resources_memory",
  "probe_sweep",
  "release_warnings",
  "resource_pools",
  "roundtrip_props",
  "sqlite_database_files",
  "tuning_env_ignored",
  "small_delimited_memory",
  "webp_fan_out_memory",
  "wide_csv_early_ceiling",
  "xlsx_sparse_wide_memory",
];

function coreTestTargetsForPath(p) {
  if (/^core\/tests\/roundtrip_props\/[^/]+\.rs$/.test(p)) return ["roundtrip_props"];
  const nested = /^core\/tests\/([^/]+)\/[^/]+\.rs$/.exec(p)?.[1];
  if (nested && CORE_TEST_TARGETS.includes(nested)) return [nested];
  const name = /^core\/tests\/([^/]+)\.rs$/.exec(p)?.[1];
  if (!name) return null;
  if (CORE_TEST_TARGETS.includes(name)) return [name];
  const aggregators = CORE_TEST_TARGETS.filter((target) => target.startsWith("integration"));
  const owners = aggregators.filter((target) => {
    try {
      return readFileSync(new URL(`../../core/tests/${target}.rs`, import.meta.url), "utf8").includes(`mod ${name};`);
    } catch {
      return false;
    }
  });
  return owners.length > 0 ? owners : aggregators;
}

const ALL_TRUE_FIELDS = [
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

/**
 * @param {string[]} paths changed paths; empty means "could not be proven" —
 *   see the module doc comment above.
 * @param {{draft?: boolean, exists?: (path: string) => boolean}} [options]
 */
export function classify(paths, options = {}) {
  const draft = Boolean(options.draft);
  const exists = options.exists ?? ((path) => existsSync(join(import.meta.dirname, "../..", path)));
  const runners = draft
    ? ["ubuntu-latest"]
    : ["ubuntu-latest", "windows-latest", "macos-latest"];

  if (paths.length === 0) {
    const result = {
      runners,
      rust_packages: WORKSPACE_MEMBERS.map((m) => CARGO_PACKAGE_NAME[m]),
      test_targets: [],
    };
    for (const field of ALL_TRUE_FIELDS) result[field] = true;
    result.docs_only = false;
    result.release_fragments = false;
    return result;
  }

  const result = {
    docs_only: false,
    release_fragments: false,
    rust: false,
    rust_packages: [],
    frontend: false,
    mockdata: false,
    core_regression: false,
    test_targets: [],
    agent_config: false,
    workflows: false,
    supply_chain: false,
    msrv: false,
    windows_package: false,
    unknown_high_risk: false,
    runners,
  };

  const packages = new Set();
  let everyPathIsProse = true;
  // A rust=true path that isn't inside any workspace-member directory (an
  // unmapped tree like .github/, a hand-edited generated file, a committed
  // dataset) can't be narrowed safely — rustPackageFor has nothing to attribute
  // it to, so section 6.3's narrowing falls back to the full workspace rather
  // than silently never checking whatever that path could affect.
  let unattributedRustPath = false;

  const coreTestTargets = new Set();
  let fullCoreTests = false;

  for (const path of paths) {
    const doc = isPlainDoc(path);
    const fragment = isReleaseFragment(path);
    const mockdata = isMockdata(path);
    const windowsPackage = isWindowsPackageInput(path);
    const frontend = isFrontendInput(path);
    const supplyChain = isSupplyChainInput(path);
    const msrv = isMsrvInput(path);
    const agentConfig = isAgentConfigInput(path);
    const coreRegression = isCoreRegressionInput(path);
    const workflows = isWorkflowsInput(path);

    const recognized =
      doc ||
      fragment ||
      mockdata ||
      windowsPackage ||
      frontend ||
      supplyChain ||
      msrv ||
      agentConfig ||
      coreRegression ||
      workflows;

    if (fragment) result.release_fragments = true;
    if (mockdata) result.mockdata = true;
    if (windowsPackage) result.windows_package = true;
    if (frontend) result.frontend = true;
    if (supplyChain) result.supply_chain = true;
    if (msrv) result.msrv = true;
    if (agentConfig) result.agent_config = true;
    if (coreRegression) result.core_regression = true;

    if (workflows) {
      // Anything under .github/ can change how any job runs, so it
      // re-enables all of them — the same fan-out ci.yml's shell classifier
      // has always applied to `.github/*` (docs/ci.md, "changes — the
      // planner").
      result.workflows = true;
      result.frontend = true;
      result.windows_package = true;
      result.supply_chain = true;
      result.msrv = true;
    }
    if (!recognized) result.unknown_high_risk = true;

    // The one deliberately coarse rule (docs/ci.md: "`rust` is deliberately
    // coarse"): anything that is not prose, a release fragment, or the
    // standalone mockdata package turns it on — including files that read as
    // purely frontend or purely agent config, because Rust tests read both
    // (xtask's generated-format/actions checks, agent-parity fixtures).
    if (RUST_READ_DOCS.includes(path) || ((doc || fragment) && !exists(path))) result.rust = true;
    if (!(doc || fragment || isMockdataPackage(path))) {
      result.rust = true;
      const owners = rustPackageFor(path);
      if (owners.length === 0) unattributedRustPath = true;
      for (const pkg of owners) packages.add(pkg);
    }

    const targets = coreTestTargetsForPath(path);
    if (targets === null) fullCoreTests = true;
    else for (const target of targets) coreTestTargets.add(target);

    if (!(doc || fragment)) everyPathIsProse = false;
  }

  result.docs_only = everyPathIsProse;
  // Full workspace when nothing was touched, when narrowing can't be proven
  // safe (an unattributed path), or as the xtask safety net below always
  // pulling it in anyway makes moot for a single-package diff — otherwise the
  // touched packages plus everyone who transitively depends on them (section
  // 6.3: "run affected-package tests and compile reverse dependents"). xtask
  // is force-included whenever anything Rust-relevant changed regardless of
  // the closure: its own tests read files no workspace member owns
  // (src/formats.generated.ts, scripts/linux/**), so narrowing it away on a
  // dependency technicality would stop protecting those invariants.
  if (result.rust) {
    const resolved =
      unattributedRustPath || packages.size === 0
        ? new Set(WORKSPACE_MEMBERS)
        : withReverseDependents(packages);
    resolved.add("xtask");
    result.rust_packages = WORKSPACE_MEMBERS.filter((m) => resolved.has(m)).map(
      (m) => CARGO_PACKAGE_NAME[m],
    );
  }
  if (!fullCoreTests) result.test_targets = [...coreTestTargets].sort();
  return result;
}

export function toGithubOutput(result) {
  const lines = [];
  for (const [key, value] of Object.entries(result)) {
    if (Array.isArray(value)) lines.push(`${key}=${JSON.stringify(value)}`);
    else lines.push(`${key}=${value}`);
  }
  return lines.join("\n");
}

function toSummaryMarkdown(result) {
  const rows = Object.entries(result).map(([key, value]) => {
    const rendered = Array.isArray(value) ? JSON.stringify(value) : String(value);
    return `| ${key} | \`${rendered}\` |`;
  });
  return ["### Plan", "", "| Route | Value |", "|---|---|", ...rows].join("\n");
}

// ---------------------------------------------------------------- CLI entry --
async function readStdin() {
  if (process.stdin.isTTY) return "";
  const chunks = [];
  const timeout = setTimeout(() => {
    process.stdin.destroy(
      new Error(
        "classify-changes: stdin read timed out after 5 seconds; pipe in the changed paths, one per line, from a command that exits, such as git diff --name-only origin/main... | node scripts/ci/classify-changes.mjs",
      ),
    );
  }, 5_000);
  try {
    for await (const chunk of process.stdin) chunks.push(chunk);
  } finally {
    clearTimeout(timeout);
  }
  return Buffer.concat(chunks).toString("utf8");
}

async function main(argv) {
  let draft = false;
  let format = "github";
  let field = null;
  let summaryFile = null;

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "--draft") draft = true;
    else if (arg === "--format") format = argv[++i];
    else if (arg === "--field") field = argv[++i];
    else if (arg === "--summary-file") summaryFile = argv[++i];
    else if (arg === "--help" || arg === "-h") {
      console.log(
        "usage: classify-changes.mjs [--draft] [--format github|json] [--field <name>] [--summary-file <path>]",
      );
      return;
    } else {
      throw new Error(`unknown flag '${arg}'`);
    }
  }

  const stdin = await readStdin();
  const paths = stdin
    .split("\n")
    .map((line) => line.trim())
    .filter((line) => line.length > 0);

  const result = classify(paths, { draft });

  if (summaryFile) {
    const fs = await import("node:fs");
    fs.appendFileSync(summaryFile, `${toSummaryMarkdown(result)}\n`);
  }

  if (field) {
    if (!(field in result)) throw new Error(`unknown field '${field}'`);
    const value = result[field];
    console.log(Array.isArray(value) ? JSON.stringify(value) : String(value));
  } else if (format === "json") {
    console.log(JSON.stringify(result, null, 2));
  } else if (format === "github") {
    console.log(toGithubOutput(result));
  } else {
    throw new Error(`unknown format '${format}'`);
  }
}

const isMain =
  process.argv[1] && import.meta.url === pathToFileURL(toNamespacedPath(process.argv[1])).href;
if (isMain) {
  main(process.argv.slice(2)).catch((error) => {
    console.error(error.message);
    process.exitCode = 1;
  });
}
