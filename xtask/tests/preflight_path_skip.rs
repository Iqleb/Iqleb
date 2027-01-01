use std::path::Path;
use std::process::{Command, Stdio};

use crate::common::git::git;

const SKIPPED: [&str; 5] = [
    "frontend-formats",
    "site-data",
    "ipc-contract",
    "ipc-contract-tests",
    "typecheck",
];

fn checkout_with_staged(paths: &[&str]) -> tempfile::TempDir {
    let checkout = tempfile::tempdir().unwrap();
    let root = checkout.path();
    git(root, &["init", "-q", "-b", "main"]);
    std::fs::write(root.join("seed"), "seed").unwrap();
    git(root, &["add", "seed"]);
    git(root, &["commit", "-q", "-m", "seed"]);
    for path in paths {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "x").unwrap();
        git(root, &["add", path]);
    }
    checkout
}

fn run_fast(checkout: &Path, skipped: &[&str]) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_xtask"));
    command
        .current_dir(checkout)
        .env("CARGO_MANIFEST_DIR", checkout.join("xtask"))
        .env_remove("IQLEB_STAGED_INDEX")
        .args(["preflight", "--profile", "fast"])
        .stdin(Stdio::null());
    for step in skipped {
        command.args(["--skip", step]);
    }
    for step in ["docs-lint", "conflict-markers", "test-hygiene"] {
        command.args(["--skip", step]);
    }
    let output = command.output().expect("run xtask");
    String::from_utf8_lossy(&output.stdout).to_string()
}

fn fast_summary(checkout: &Path) -> String {
    run_fast(checkout, &["fmt", "clippy", "agent-skills", "agent-parity"])
}

fn path_skipped(summary: &str, step: &str) -> bool {
    summary
        .lines()
        .any(|line| line.starts_with(&format!("SKIP  {step}  — no app or frontend path staged")))
}

#[test]
fn inert_staged_paths_skip_the_app_and_frontend_steps_with_the_rule_named() {
    let checkout = checkout_with_staged(&["core/tests/x.rs", "docs/README.md"]);
    let summary = fast_summary(checkout.path());
    for step in SKIPPED {
        assert!(path_skipped(&summary, step), "{step}\n{summary}");
    }
    assert!(
        summary.contains("fast-profile staged-path rule"),
        "{summary}"
    );
}

#[test]
fn an_app_path_in_the_stage_or_an_empty_stage_runs_every_step() {
    for staged in [&["core/tests/x.rs", "src-tauri/src/lib.rs"][..], &[]] {
        let checkout = checkout_with_staged(staged);
        let summary = fast_summary(checkout.path());
        for step in SKIPPED {
            assert!(
                !path_skipped(&summary, step),
                "{staged:?} {step}\n{summary}"
            );
        }
    }
}

#[test]
fn a_merge_in_progress_runs_every_step() {
    let checkout = checkout_with_staged(&["docs/ci.md"]);
    let head = git(checkout.path(), &["rev-parse", "HEAD"]);
    std::fs::write(checkout.path().join(".git/MERGE_HEAD"), format!("{head}\n")).unwrap();
    let summary = fast_summary(checkout.path());
    for step in SKIPPED {
        assert!(!path_skipped(&summary, step), "{step}\n{summary}");
    }
}

#[test]
fn a_missing_node_modules_folder_stops_the_fast_profile_before_it_compiles() {
    let pnpm = if cfg!(windows) { "pnpm.cmd" } else { "pnpm" };
    if Command::new(pnpm).arg("--version").output().is_err() {
        return;
    }
    let checkout = checkout_with_staged(&["src/app.ts"]);
    let repo_pkg = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("package.json");
    let manifest = std::fs::read_to_string(repo_pkg)
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|json| json.get("packageManager").cloned())
        .map(|pm| serde_json::json!({ "packageManager": pm }).to_string())
        .unwrap_or_else(|| "{}".to_string());
    std::fs::write(checkout.path().join("package.json"), manifest).unwrap();
    let summary = run_fast(checkout.path(), &["fmt", "agent-skills", "agent-parity"]);
    assert!(summary.contains("FAIL  typecheck"), "{summary}");
    for step in ["clippy", "ipc-contract", "ipc-contract-tests"] {
        assert!(
            summary.contains(&format!("SKIP  {step}  — an earlier check failed")),
            "{step}\n{summary}"
        );
    }
}
