use super::path_skip::path_skip_reason;

const SKIPPED: [&str; 5] = [
    "frontend-formats",
    "site-data",
    "ipc-contract",
    "ipc-contract-tests",
    "typecheck",
];
const ALWAYS_RUN: [&str; 4] = ["fmt", "clippy", "agent-skills", "agent-parity"];

fn staged(paths: &[&str]) -> Vec<String> {
    paths.iter().map(|path| path.to_string()).collect()
}

fn skipped_steps(paths: &[&str], merging: bool) -> Vec<&'static str> {
    let staged = staged(paths);
    SKIPPED
        .into_iter()
        .filter(|step| path_skip_reason(step, &staged, merging).is_some())
        .collect()
}

#[test]
fn inert_paths_skip_every_app_and_frontend_step_with_the_rule_named() {
    let paths = staged(&["core/tests/x.rs", "docs/README.md"]);
    for step in SKIPPED {
        let reason = path_skip_reason(step, &paths, false).expect(step);
        assert!(
            reason.starts_with("no app or frontend path staged"),
            "{reason}"
        );
        assert!(reason.contains("staged-path rule"), "{reason}");
    }
}

#[test]
fn every_inert_directory_skips_on_its_own() {
    for path in [
        "core/tests/a.rs",
        "cli/tests/a.rs",
        "xtask/tests/a.rs",
        "xtask/src/bench/runner.rs",
        "docs/ci.md",
        "scripts/a.mjs",
        ".agents/a",
        ".claude/a",
        ".githooks/pre-commit",
    ] {
        assert_eq!(skipped_steps(&[path], false), SKIPPED, "{path}");
    }
}

#[test]
fn each_path_class_that_can_affect_a_step_runs_everything() {
    for path in [
        "core/src/lib.rs",
        "src/App.tsx",
        "src-tauri/src/lib.rs",
        "core-formats/src/lib.rs",
        "package.json",
        "pnpm-lock.yaml",
        "tsconfig.json",
        "vite.config.ts",
        "Cargo.toml",
        "Cargo.lock",
        "xtask/src/ipc_contract.rs",
        "xtask/src/frontend_formats.rs",
        "xtask/src/site_data.rs",
        "website/data/formats.json",
        "xtask/src/preflight/exec.rs",
        "xtask/src/dev/all.rs",
        "scripts/windows/register.ps1",
        "core/tests/fixtures/fonts/latin.ttf",
        "xtask/src/main.rs",
        "xtask/Cargo.toml",
        "src/ipc.generated.ts",
        "src/formats.generated.ts",
        "rust-toolchain.toml",
        "README.md",
        "cli/src/lib.rs",
    ] {
        assert!(skipped_steps(&[path], false).is_empty(), "{path}");
    }
}

#[test]
fn a_mixed_change_runs_everything() {
    assert!(skipped_steps(&["docs/ci.md", "core/tests/a.rs", "src/App.tsx"], false).is_empty());
}

#[test]
fn a_rename_out_of_src_counts_both_paths() {
    assert!(skipped_steps(&["src/old.ts", "docs/new.ts"], false).is_empty());
}

#[test]
fn an_empty_stage_runs_everything() {
    assert!(skipped_steps(&[], false).is_empty());
}

#[test]
fn a_merge_in_progress_runs_everything() {
    assert!(skipped_steps(&["docs/ci.md"], true).is_empty());
}

#[test]
fn a_path_that_only_looks_like_an_inert_directory_runs_everything() {
    assert!(skipped_steps(
        &["docs-extra/a.md", "core/tests-extra/a.rs", "scripts"],
        false
    )
    .is_empty());
}

#[test]
fn cheap_path_independent_steps_are_never_path_skipped() {
    let paths = staged(&["docs/ci.md"]);
    for step in ALWAYS_RUN {
        assert!(path_skip_reason(step, &paths, false).is_none(), "{step}");
    }
}
