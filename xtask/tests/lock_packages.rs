use std::path::Path;
use std::process::{Command, Output, Stdio};

use crate::common::git::git;

const BASE_LOCK: &str = "version = 4\n\n[[package]]\nname = \"keep\"\nversion = \"1.0.0\"\n\n[[package]]\nname = \"gone\"\nversion = \"0.2.0\"\n";

fn checkout() -> tempfile::TempDir {
    let checkout = tempfile::tempdir().unwrap();
    let root = checkout.path();
    git(root, &["init", "-q", "-b", "main"]);
    std::fs::write(root.join("Cargo.lock"), BASE_LOCK).unwrap();
    git(root, &["add", "Cargo.lock"]);
    git(root, &["commit", "-q", "-m", "seed"]);
    checkout
}

fn lock_with(checkout: &Path, lock: &str) {
    std::fs::write(checkout.join("Cargo.lock"), lock).unwrap();
}

fn run(checkout: &Path, pr_text: Option<&Path>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_xtask"));
    command
        .current_dir(checkout)
        .env("CARGO_MANIFEST_DIR", checkout.join("xtask"))
        .env_remove("IQLEB_PR_TEXT")
        .arg("lock-packages")
        .stdin(Stdio::null());
    if let Some(path) = pr_text {
        command.env("IQLEB_PR_TEXT", path);
    }
    command.output().expect("run xtask")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn with_added(extra: &str) -> String {
    format!("{BASE_LOCK}\n[[package]]\nname = \"{extra}\"\nversion = \"2.0.0\"\n")
}

#[test]
fn unchanged_lock_prints_the_skip_line_and_passes() {
    let checkout = checkout();
    let output = run(checkout.path(), None);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(text(&output.stdout).contains("SKIP: Cargo.lock unchanged"));
}

#[test]
fn added_package_without_a_decision_fails_and_names_how_to_pass() {
    let checkout = checkout();
    lock_with(checkout.path(), &with_added("fresh"));
    let output = run(checkout.path(), None);
    assert!(!output.status.success());
    assert!(text(&output.stdout).contains("+ fresh 2.0.0"));
    let stderr = text(&output.stderr);
    assert!(
        stderr.contains("fresh") && stderr.contains("DECISION:"),
        "{stderr}"
    );
    assert!(stderr.contains("IQLEB_PR_TEXT"), "{stderr}");
}

#[test]
fn decision_line_in_the_pr_text_file_passes() {
    let checkout = checkout();
    lock_with(checkout.path(), &with_added("fresh"));
    let body = checkout.path().join("pr.md");
    std::fs::write(&body, "summary\n  DECISION: fresh, issue comment 1\n").unwrap();
    let output = run(checkout.path(), Some(&body));
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(text(&output.stdout).contains("+ fresh 2.0.0"));
}

#[test]
fn decision_line_in_a_commit_message_on_the_branch_passes() {
    let checkout = checkout();
    git(checkout.path(), &["checkout", "-q", "-b", "feature"]);
    lock_with(checkout.path(), &with_added("fresh"));
    git(
        checkout.path(),
        &[
            "commit",
            "-q",
            "-am",
            "add fresh\n\nDECISION: fresh, issue comment 1",
        ],
    );
    let output = run(checkout.path(), None);
    assert!(output.status.success(), "{}", text(&output.stderr));
}

#[test]
fn empty_decision_line_does_not_count() {
    let checkout = checkout();
    lock_with(checkout.path(), &with_added("fresh"));
    let body = checkout.path().join("pr.md");
    std::fs::write(&body, "DECISION:\nnot a DECISION: line\n").unwrap();
    assert!(!run(checkout.path(), Some(&body)).status.success());
}

#[test]
fn missing_pr_text_file_is_an_error() {
    let checkout = checkout();
    lock_with(checkout.path(), &with_added("fresh"));
    let output = run(checkout.path(), Some(&checkout.path().join("absent.md")));
    assert!(!output.status.success());
    assert!(text(&output.stderr).contains("IQLEB_PR_TEXT"));
}

#[test]
fn version_bump_and_removal_print_both_sides_and_pass() {
    let checkout = checkout();
    lock_with(
        checkout.path(),
        "version = 4\n\n[[package]]\nname = \"keep\"\nversion = \"1.1.0\"\n",
    );
    let output = run(checkout.path(), None);
    assert!(output.status.success(), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    for line in ["+ keep 1.1.0", "- keep 1.0.0", "- gone 0.2.0"] {
        assert!(stdout.contains(line), "{stdout}");
    }
}

#[test]
fn a_package_main_dropped_after_the_merge_base_is_not_an_added_package() {
    let checkout = checkout();
    git(checkout.path(), &["branch", "feature"]);
    lock_with(
        checkout.path(),
        "version = 4\n\n[[package]]\nname = \"keep\"\nversion = \"1.0.0\"\n",
    );
    git(checkout.path(), &["commit", "-q", "-am", "drop gone"]);
    git(checkout.path(), &["checkout", "-q", "feature"]);
    let output = run(checkout.path(), None);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(text(&output.stdout).contains("SKIP: Cargo.lock unchanged"));
}
