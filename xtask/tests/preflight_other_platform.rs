#![cfg(unix)]

use std::path::Path;
use std::process::{Command, Stdio};

use crate::common::git::git;
use crate::common::preflight_steps;

fn checkout_with(staged: &str) -> tempfile::TempDir {
    let checkout = tempfile::tempdir().unwrap();
    let root = checkout.path();
    git(root, &["init", "-q", "-b", "main"]);
    std::fs::write(root.join("seed"), "seed").unwrap();
    git(root, &["add", "seed"]);
    git(root, &["commit", "-q", "-m", "seed"]);
    let file = root.join(staged);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "x").unwrap();
    git(root, &["add", staged]);
    checkout
}

fn git_only_path() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let git = String::from_utf8(Command::new("which").arg("git").output().unwrap().stdout).unwrap();
    std::os::unix::fs::symlink(git.trim(), dir.path().join("git")).unwrap();
    dir
}

fn preflight_command(checkout: &Path, path: &Path, extra: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_xtask"));
    command
        .current_dir(checkout)
        .env("PATH", path)
        .env("CARGO_MANIFEST_DIR", checkout.join("xtask"))
        .env_remove("IQLEB_STAGED_INDEX")
        .args(["preflight"]);
    for step in preflight_steps("FULL_STEPS") {
        if step != "other-platform" {
            command.args(["--skip", &step]);
        }
    }
    command.args(extra).stdin(Stdio::null());
    command
}

fn preflight_succeeds(checkout: &Path, extra: &[&str]) -> bool {
    let path = git_only_path();
    preflight_command(checkout, path.path(), extra)
        .output()
        .expect("run xtask")
        .status
        .success()
}

fn platform_line(checkout: &Path, extra: &[&str]) -> String {
    let path = git_only_path();
    let output = preflight_command(checkout, path.path(), extra)
        .output()
        .expect("run xtask");
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .find(|line| {
            line.starts_with("SKIP  other-platform")
                || line.starts_with("FAIL  other-platform")
                || line.starts_with("PASS  other-platform")
        })
        .unwrap_or("no other-platform line")
        .to_string()
}

#[test]
fn a_documentation_only_diff_skips_the_check_with_its_reason() {
    let line = platform_line(checkout_with("notes/a.txt").path(), &[]);
    assert_eq!(
        line,
        "SKIP  other-platform  — only paths that cannot affect other-platform changed vs origin/main [diff-safe]"
    );
}

#[test]
fn a_rust_diff_without_the_toolchain_skips_naming_the_windows_target() {
    let line = platform_line(checkout_with("a.rs").path(), &[]);
    assert!(line.starts_with("SKIP  other-platform"), "{line}");
    assert!(line.contains("x86_64-pc-windows-gnu"), "{line}");
}

#[test]
fn skip_other_platform_is_named_in_the_summary() {
    let line = platform_line(checkout_with("a.rs").path(), &["--skip", "other-platform"]);
    assert_eq!(line, "SKIP  other-platform  — --skip other-platform");
}

#[test]
fn all_steps_runs_the_check_on_a_documentation_only_diff() {
    let line = platform_line(checkout_with("notes/a.txt").path(), &["--all-steps"]);
    assert!(line.contains("x86_64-pc-windows-gnu"), "{line}");
    assert!(!line.contains("diff-safe"), "{line}");
}

#[test]
fn a_lockfile_diff_without_the_toolchain_fails_naming_the_windows_target() {
    let line = platform_line(checkout_with("Cargo.lock").path(), &[]);
    assert!(line.starts_with("FAIL  other-platform  — "), "{line}");
    assert!(
        line.contains("rustup target add x86_64-pc-windows-gnu"),
        "{line}"
    );
}

#[test]
fn a_failed_other_platform_step_makes_preflight_exit_non_zero() {
    assert!(!preflight_succeeds(checkout_with("Cargo.lock").path(), &[]));
    assert!(preflight_succeeds(checkout_with("a.rs").path(), &[]));
}

#[test]
fn the_manifests_that_change_dependencies_fail_and_their_lookalikes_do_not() {
    for path in ["Cargo.toml", "core/Cargo.toml", "core/fuzz/Cargo.toml"] {
        let line = platform_line(checkout_with(path).path(), &[]);
        assert!(line.starts_with("FAIL  other-platform"), "{path}: {line}");
    }
    for path in [
        "Cargo.toml.bak",
        "notes/Cargo.toml.md",
        "core/fuzz/Cargo.lock",
        "core/Cargo.lock",
    ] {
        let line = platform_line(checkout_with(path).path(), &[]);
        assert!(line.starts_with("SKIP  other-platform"), "{path}: {line}");
    }
}

#[test]
fn a_documentation_diff_keeps_its_skip_and_passes() {
    let checkout = checkout_with("notes/a.md");
    assert!(preflight_succeeds(checkout.path(), &[]));
}

#[test]
fn allow_skip_keeps_the_skip_for_a_lockfile_diff_and_labels_it() {
    let checkout = checkout_with("Cargo.lock");
    let line = platform_line(checkout.path(), &["--allow-skip", "other-platform"]);
    assert!(line.starts_with("SKIP  other-platform  — "), "{line}");
    assert!(line.ends_with("(allowed)"), "{line}");
    assert!(preflight_succeeds(
        checkout.path(),
        &["--allow-skip", "other-platform"]
    ));
}

#[test]
fn an_explicit_skip_of_the_step_still_wins_for_a_lockfile_diff() {
    let line = platform_line(
        checkout_with("Cargo.lock").path(),
        &["--skip", "other-platform"],
    );
    assert_eq!(line, "SKIP  other-platform  — --skip other-platform");
}
