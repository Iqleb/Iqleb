pub(super) const MSRV_STEP: &str = "msrv";
pub(super) const INDEPENDENT_READERS_STEP: &str = "independent-readers";
pub(crate) const FULL_STEPS: &[&str] = &[
    "fmt",
    "clippy",
    "clippy-features",
    "test",
    "closure-copies",
    "ipc-contract",
    "msrv",
    "fuzzing-build",
    "api-surface",
    "typecheck",
    "frontend",
    "node-script-tests",
    "gui-smoke",
    "docs-lint",
    "conflict-markers",
    "test-hygiene",
    "alloc-lint",
    "module-graph",
    "independent-readers",
    "mockdata",
    "test-registry",
    "deny",
    "lock-packages",
    "network-crates",
    "pe-imports",
    "third-party-notices",
    "other-platform",
];
pub(crate) const FAST_STEPS: &[&str] = &[
    "fmt",
    "frontend-formats",
    "site-data",
    "agent-skills",
    "agent-parity",
    "docs-lint",
    "conflict-markers",
    "test-hygiene",
    "alloc-lint",
    "module-graph",
    "registration",
    "typecheck",
    "clippy",
    "ipc-contract",
    "ipc-contract-tests",
];
pub(crate) const FMT_PACKAGES: &[&str] = &[
    "iqleb-formats",
    "iqleb-addons",
    "iqleb-addon-runner",
    "iqleb-addon-author",
    "iqleb-core",
    "iqleb-cli",
    "iqleb",
    "iqleb-shell-ext",
    "xtask",
    "iqleb-bench",
    "iqleb-image",
];

pub(crate) fn fmt_check_args(package: &str) -> [&str; 5] {
    ["fmt", "-p", package, "--", "--check"]
}
pub(crate) const FULL_CLIPPY_ARGS: &[&str] = &[
    "clippy",
    "--workspace",
    "--all-targets",
    "--locked",
    "--",
    "-D",
    "warnings",
];
pub(crate) const FRONTEND_FORMATS_CHECK_ARGS: &[&str] =
    &["xtask", "gen-frontend-formats", "--check"];
pub(crate) const SITE_DATA_CHECK_ARGS: &[&str] = &["xtask", "gen-site-data", "--check"];
pub(crate) const AGENT_SKILLS_CHECK_ARGS: &[&str] = &["xtask", "gen-agent-skills", "--check"];
pub(crate) const FEATURE_CLIPPY_ARGS: &[&str] = &[
    "clippy",
    "-p",
    "iqleb",
    "-p",
    "iqleb-core",
    "-p",
    "iqleb-cli",
    "--features",
    "iqleb/ts-export,iqleb-core/fuzzing",
    "--all-targets",
    "--locked",
    "--",
    "-D",
    "warnings",
];
pub(crate) const PREVIEW_CLIPPY_ARGS: &[&str] = &[
    "clippy",
    "-p",
    "iqleb-core",
    "--lib",
    "--locked",
    "--",
    "-D",
    "warnings",
];
pub(crate) const PREVIEW_DOC_ARGS: &[&str] = &["doc", "-p", "iqleb-core", "--no-deps", "--locked"];
pub(crate) const PREVIEW_DOC_ENV: &[(&str, &str)] = &[("RUSTDOCFLAGS", "-D warnings")];
pub(super) const IPC_CONTRACT_TEST_ARGS: &[&str] =
    &["test", "-p", "iqleb", "--features", "ts-export", "--locked"];
pub(super) const FAST_CLIPPY_ARGS: &[&str] =
    &["clippy", "--workspace", "--locked", "--", "-D", "warnings"];
pub(crate) const FULL_TEST_ARGS: &[&str] = &[
    "test",
    "--workspace",
    "--locked",
    "--no-fail-fast",
    "--features",
    "iqleb/ts-export",
];
pub(crate) const HEAVY_TEST_PASSES: &[&[&str]] = &[
    &["integration", "integration_text", "integration_archives"],
    &[
        "integration_documents",
        "integration_spreadsheets",
        "integration_markup",
        "integration_columnar",
    ],
];
pub(crate) fn heavy_test_passes(base_args: &[&str]) -> &'static [&'static [&'static str]] {
    if base_args == FULL_TEST_ARGS {
        HEAVY_TEST_PASSES
    } else {
        &[]
    }
}

pub(crate) fn heavy_test_pass_args(targets: &[&'static str]) -> Vec<&'static str> {
    let mut args = FULL_TEST_ARGS.to_vec();
    args.push("--no-run");
    for target in targets {
        args.extend(["--test", target]);
    }
    args
}
pub(crate) const XTASK_TEST_ARGS: &[&str] = &[
    "test",
    "--workspace",
    "--locked",
    "--no-fail-fast",
    "--features",
    "iqleb/ts-export",
    "--bin",
    "xtask",
    "--test",
    "integration_xtask",
];
pub(super) const FRONTEND_SCRIPTS: &[&str] = &["test", "build"];
pub(super) const GUI_SMOKE_SCRIPT: &str = "gui-smoke";
pub(super) const NODE_MODULES_STEP: &str = "node-modules";
pub(super) const GUI_SMOKE_BROWSER_ARGS: &[&str] = &["scripts/gui-smoke-chrome.mjs"];
pub(super) const NODE_SUITES_SCRIPT: &str = "scripts/ci/node-suites.mjs";
pub(super) const NODE_SCRIPT_TESTS: &[&str] = &[
    "scripts/bench-merge.test.mjs",
    "scripts/bench-sweep.test.mjs",
    "scripts/ci/change-impact.test.mjs",
    "scripts/ci/classify-changes.test.mjs",
    "scripts/ci/node-suites.test.mjs",
    "scripts/ci/repository-integrity.test.mjs",
    "scripts/ci/comment-only.test.mjs",
    "scripts/ci/test-shards.test.mjs",
    "scripts/ci/workflow-rules.test.mjs",
    "scripts/ci/staged-guard.test.mjs",
    "scripts/ci/light-commit.test.mjs",
    "scripts/ci/conflict-markers.test.mjs",
    "scripts/ci/test-hygiene.test.mjs",
    "scripts/ci/protected-paths.test.mjs",
    "scripts/ci/locked-tests.test.mjs",
    "scripts/ci/comment-gates.test.mjs",
    "scripts/ci/docs-lint.test.mjs",
    "scripts/ci/pr-body-check.test.mjs",
    "scripts/ci/pr-body-sweep.test.mjs",
    "scripts/ci/pr-body-attribution.test.mjs",
    "scripts/ci/pr-contract.test.mjs",
    "scripts/ci/review-packet.test.mjs",
    "scripts/ci/resolver-selfcheck.test.mjs",
    "scripts/ci/withheld-check.test.mjs",
    "scripts/ci/withheld-hooks.test.mjs",
    "scripts/ci/issue-yield.test.mjs",
    "scripts/ci/issue-forms-check.test.mjs",
    "scripts/ci/auto-label-map.test.mjs",
    "scripts/ci/throughput-numbers.test.mjs",
    "scripts/ci/frontend-audit.test.mjs",
    "scripts/gui-smoke-chrome.test.mjs",
    "scripts/gui-smoke-cleanup.test.mjs",
    "scripts/gui-smoke-matrix.test.mjs",
    "scripts/gui-smoke-parallel.test.mjs",
    "scripts/gui-smoke-wait.test.mjs",
    "scripts/png-diff.test.mjs",
    "scripts/contact-sheet.test.mjs",
    "scripts/prune-target.test.mjs",
    "scripts/e2e/args.test.mjs",
    "scripts/e2e/checks.test.mjs",
    "scripts/e2e/driver.test.mjs",
    "scripts/e2e/launch.test.mjs",
    "scripts/e2e/png.test.mjs",
    "scripts/e2e/samples.test.mjs",
    "scripts/e2e/webdriver.test.mjs",
    "scripts/linux/build-deb.test.mjs",
    "scripts/linux/deb-checks.test.mjs",
    "scripts/linux/e2e-deb.test.mjs",
    "scripts/agent-issue.test.mjs",
    "scripts/agent-worktree.test.mjs",
    "scripts/agent-worktree-clean.test.mjs",
    "scripts/watch-command.test.mjs",
    "scripts/watch-command-names.test.mjs",
    "scripts/watch-command-nested-wait.test.mjs",
    "scripts/watch-command-orphan.test.mjs",
    "scripts/merge-batch.test.mjs",
    "scripts/public-export.test.mjs",
    "website/test/build.test.mjs",
    "website/test/resolve.test.mjs",
    "scripts/merge-lock.test.mjs",
    "scripts/sweep-evidence.test.mjs",
    "scripts/diff-run.test.mjs",
    "scripts/diff-fixtures.test.mjs",
    "scripts/corpus-manifest.test.mjs",
    "scripts/corpus-classify.test.mjs",
    "scripts/corpus-run.test.mjs",
    "scripts/corpus-wpt-webvtt.test.mjs",
    "scripts/corpus-marker-sheets.test.mjs",
    "scripts/locales.test.mjs",
    "scripts/mutation-sweep.test.mjs",
    "scripts/mutation-sweep-output.test.mjs",
    "scripts/mutation-sweep-verify-body.test.mjs",
    "scripts/mutation-sweep-sample.test.mjs",
    "scripts/move-proof.test.mjs",
    "scripts/mutation-sweep-changed.test.mjs",
    "scripts/mutation-sweep-operators.test.mjs",
    "scripts/fork-merge-check.test.mjs",
    ".agents/policy/changed-files.test.mjs",
    ".codex/hooks/session-start.test.mjs",
    ".codex/hooks/smoke.test.mjs",
    "scripts/api-surface.test.mjs",
    "scripts/ci/closure-copies.test.mjs",
];
pub(super) const CONFLICT_MARKERS_FAST_ARGS: &[&str] =
    &["scripts/ci/conflict-markers.mjs", "--staged"];
pub(super) const CONFLICT_MARKERS_FULL_ARGS: &[&str] =
    &["scripts/ci/conflict-markers.mjs", "--base"];
pub(super) const TEST_HYGIENE_FAST_ARGS: &[&str] = &["scripts/ci/test-hygiene.mjs", "--staged"];
pub(crate) const TEST_HYGIENE_FULL_ARGS: &[&str] = &["scripts/ci/test-hygiene.mjs", "--base"];

pub(super) fn with_base<'a>(args: &[&'a str], base: &'a str) -> Vec<&'a str> {
    [args, &[base]].concat()
}
pub(super) const REGISTRATION_ARGS: &[&str] = &[
    "--test",
    "--test-name-pattern=CORE_TEST_TARGETS matches",
    "scripts/ci/classify-changes.test.mjs",
];
pub(super) const MOCKDATA_TEST_ARGS: &[&str] =
    &["run", "--project", "tools/mockdata", "--locked", "pytest"];

pub(super) fn xtask_tail(args: &[&str]) -> Vec<String> {
    args[2..].iter().map(|arg| arg.to_string()).collect()
}
