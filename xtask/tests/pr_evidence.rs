use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use crate::common::git::git;
use sha2::{Digest, Sha256};

fn commit_file(dir: &Path, name: &str) {
    let path = dir.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let branch = git(dir, &["branch", "--show-current"]);
    std::fs::write(path, format!("{name} on {branch}")).unwrap();
    git(dir, &["add", name]);
    git(dir, &["commit", "-q", "-m", name]);
}

struct Fixture {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        Self::changing("topic")
    }

    fn changing(pr_file: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        std::fs::create_dir_all(root.join("xtask")).unwrap();
        git(&root, &["init", "-q", "-b", "main"]);
        commit_file(&root, "base");
        git(&root, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
        git(&root, &["checkout", "-q", "-b", "topic"]);
        commit_file(&root, pr_file);
        Self { _dir: dir, root }
    }

    fn rev(&self, name: &str) -> String {
        git(&self.root, &["rev-parse", name])
    }

    fn advance_main(&self, files: &[&str]) -> String {
        git(&self.root, &["checkout", "-q", "main"]);
        for file in files {
            commit_file(&self.root, file);
        }
        let moved = self.rev("HEAD");
        git(
            &self.root,
            &["update-ref", "refs/remotes/origin/main", &moved],
        );
        git(&self.root, &["checkout", "-q", "topic"]);
        moved
    }

    fn state(&self, prefix: &str) -> PathBuf {
        let digest = Sha256::digest(self.root.to_string_lossy().as_bytes());
        let key: String = digest.iter().take(6).map(|b| format!("{b:02x}")).collect();
        self.root.join(".git").join(format!("{prefix}-{key}.txt"))
    }

    fn save(&self, summary: &str, dirty: &str) {
        let head = self.rev("HEAD");
        let tree = self.rev("HEAD^{tree}");
        let base = self.rev("origin/main");
        std::fs::write(
            self.state("iqleb-preflight"),
            format!("HEAD {head}\nTREE {tree}\nBASE {base}\nDIRTY {dirty}\n---\n{summary}"),
        )
        .unwrap();
    }

    fn pass_merge_check(&self) {
        std::fs::write(
            self.state("iqleb-merge-check"),
            format!(
                "HEAD {}\nBASE {}\n",
                self.rev("HEAD"),
                self.rev("origin/main")
            ),
        )
        .unwrap();
    }

    fn output(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_xtask"))
            .arg("pr-evidence")
            .args(args)
            .env("CARGO_MANIFEST_DIR", self.root.join("xtask"))
            .current_dir(&self.root)
            .stdin(Stdio::null())
            .output()
            .expect("run xtask")
    }

    fn evidence(&self, args: &[&str]) -> (bool, String) {
        let output = self.output(args);
        (
            output.status.success(),
            String::from_utf8_lossy(&output.stdout).into_owned(),
        )
    }

    fn verdict(&self) -> String {
        let (ok, text) = self.evidence(&[]);
        assert!(ok);
        text.lines()
            .find(|line| line.starts_with("PREFLIGHT ON THE FINAL HEAD: "))
            .expect("verdict line")
            .to_string()
    }
}

fn verdict(summary: &str) -> String {
    let fixture = Fixture::new();
    fixture.save(summary, "no");
    fixture.verdict()
}

const PASSING: &str = "ROOT  r\nHEAD  h\nPASS  fmt  (0.1s)\nPASS  clippy  (0.1s)\nPASS  test  (0.1s)\nPASS  ipc-contract  (0.1s)\nPASS  api-surface  (0.1s)\nPASS  typecheck  (0.1s)\nPASS  frontend  (0.1s)\nPASS  gui-smoke  (0.1s)\nPASS  other-platform  (0.1s)\n";

#[test]
fn prints_facts_and_reports_no_saved_preflight() {
    let fixture = Fixture::new();
    let (ok, text) = fixture.evidence(&[]);
    assert!(ok);
    let head = fixture.rev("HEAD");
    let tree = fixture.rev("HEAD^{tree}");
    let base = fixture.rev("origin/main");
    assert!(text.contains(&format!("- Base: {base} (origin/main, merged: yes)")));
    assert!(text.contains(&format!("- Head: {head}")));
    assert!(text.contains(&format!("- Tree: {tree}")));
    assert!(text.contains("- Branch: topic"));
    assert!(text.contains("- Working tree clean: yes"));
    assert!(text.contains(" CPUs, euid "));
    assert!(text.contains("PREFLIGHT ON THE FINAL HEAD: NO (no saved preflight)"));
}

#[test]
fn a_saved_preflight_on_the_current_head_is_accepted_and_printed() {
    let fixture = Fixture::new();
    fixture.save(PASSING, "no");
    let (_, text) = fixture.evidence(&[]);
    assert!(text.contains("PASS  fmt  (0.1s)"));
    assert!(text.contains(&format!(
        "- Base: {} (origin/main, merged: yes)",
        fixture.rev("origin/main")
    )));
    assert!(text
        .lines()
        .any(|line| line == "PREFLIGHT ON THE FINAL HEAD: yes"));
}

#[test]
fn slowest_lines_naming_a_binary_by_its_package_are_printed_and_accepted() {
    let fixture = Fixture::new();
    let summary = PASSING.replace(
        "PASS  test  (0.1s)\n",
        "PASS  test  (0.1s)\n      slowest: iqleb_core/integration 182.2 s\n      slowest: iqleb_cli/integration 141.6 s\n",
    );
    fixture.save(&summary, "no");
    let (_, text) = fixture.evidence(&[]);
    assert!(text.contains("      slowest: iqleb_core/integration 182.2 s\n      slowest: iqleb_cli/integration 141.6 s"));
    assert!(text.contains("PREFLIGHT ON THE FINAL HEAD: yes"));
}

#[test]
fn a_later_commit_names_both_shas() {
    let fixture = Fixture::new();
    fixture.save(PASSING, "no");
    let saved = fixture.rev("HEAD");
    commit_file(&fixture.root, "later");
    let current = fixture.rev("HEAD");
    assert_eq!(
        fixture.verdict(),
        format!(
            "PREFLIGHT ON THE FINAL HEAD: NO (saved HEAD {saved}, current HEAD {current}: commit {current} is not a merge of origin/main)"
        )
    );
}

#[test]
fn a_dirty_working_tree_is_reported_and_voids_the_verdict() {
    let fixture = Fixture::new();
    fixture.save(PASSING, "no");
    std::fs::write(fixture.root.join("scratch"), "x").unwrap();
    let (_, text) = fixture.evidence(&[]);
    assert!(text.contains("- Working tree clean: no"));
    assert!(text.contains("PREFLIGHT ON THE FINAL HEAD: NO (the working tree is dirty)"));
}

#[test]
fn a_failed_or_dirty_saved_preflight_is_not_accepted() {
    assert_eq!(
        verdict("ROOT  r\nHEAD  h\nFAIL  clippy\n"),
        "PREFLIGHT ON THE FINAL HEAD: NO (the saved preflight failed)"
    );
    let fixture = Fixture::new();
    fixture.save(PASSING, "yes");
    assert_eq!(
        fixture.verdict(),
        "PREFLIGHT ON THE FINAL HEAD: NO (the saved preflight ran on a dirty tree)"
    );
}

#[test]
fn each_worktree_reads_only_its_own_saved_summary() {
    let fixture = Fixture::new();
    fixture.save(PASSING, "no");
    let other = fixture.root.with_file_name("other");
    git(
        &fixture.root,
        &[
            "worktree",
            "add",
            "-q",
            other.to_str().unwrap(),
            "-b",
            "second",
        ],
    );
    std::fs::create_dir_all(other.join("xtask")).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("pr-evidence")
        .env("CARGO_MANIFEST_DIR", other.join("xtask"))
        .current_dir(&other)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("NO (no saved preflight)"), "{text}");
}

#[test]
fn unknown_arguments_fail_with_usage() {
    let fixture = Fixture::new();
    let (ok, _) = fixture.evidence(&["--bogus"]);
    assert!(!ok);
}

#[test]
fn help_lists_the_command() {
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["pr-evidence", "--help"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&output.stdout).contains("cargo xtask pr-evidence [--fetch]"));
}

#[test]
fn help_describes_moved_base_acceptance_and_base_lag() {
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["pr-evidence", "--help"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(
        !text.contains("HEAD contains the current origin/main"),
        "{text}"
    );
    assert!(text.contains("A moved origin/main is accepted"), "{text}");
    assert!(text.contains("`Base lag` line"), "{text}");
    let merge_check = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["merge-check", "--help"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&merge_check.stdout);
    assert!(
        text.contains("A clean exit 0 records HEAD and base for pr-evidence"),
        "{text}"
    );
}

#[test]
fn fetch_refreshes_origin_main_before_reporting() {
    let fixture = Fixture::new();
    let url = fixture.root.to_str().unwrap().to_string();
    git(&fixture.root, &["remote", "add", "origin", &url]);
    git(&fixture.root, &["checkout", "-q", "main"]);
    commit_file(&fixture.root, "upstream");
    let moved = fixture.rev("HEAD");
    git(&fixture.root, &["checkout", "-q", "topic"]);
    let (ok, stale) = fixture.evidence(&[]);
    assert!(ok && !stale.contains(&format!("- Base: {moved}")));
    let (ok, fresh) = fixture.evidence(&["--fetch"]);
    assert!(!ok && fresh.is_empty(), "{fresh}");
    assert_eq!(fixture.rev("refs/remotes/origin/main"), moved);
}

#[test]
fn a_failed_fetch_is_an_error() {
    let fixture = Fixture::new();
    let (ok, _) = fixture.evidence(&["--fetch"]);
    assert!(!ok);
}

#[test]
fn a_detached_head_is_reported_and_a_missing_origin_main_is_refused() {
    let fixture = Fixture::new();
    git(&fixture.root, &["checkout", "-q", "--detach"]);
    let (ok, text) = fixture.evidence(&[]);
    assert!(ok);
    assert!(text.contains("- Branch: (detached)"));
    git(
        &fixture.root,
        &["update-ref", "-d", "refs/remotes/origin/main"],
    );
    let (ok, text) = fixture.evidence(&[]);
    assert!(!ok && text.is_empty(), "{text}");
}

#[test]
fn a_preflight_that_skipped_a_required_step_is_not_accepted() {
    assert_eq!(
        verdict(
            "ROOT  r\nHEAD  h\nSKIP  test  — skipped\nSKIP  gui-smoke  — skipped\nSKIP  msrv  — opt-in\n"
        ),
        "PREFLIGHT ON THE FINAL HEAD: NO (steps skipped: test, gui-smoke)"
    );
    assert_eq!(
        verdict(&format!(
            "{PASSING}SKIP  msrv  — opt-in\nSKIP  deny  — none\n"
        )),
        "PREFLIGHT ON THE FINAL HEAD: yes"
    );
}

#[test]
fn a_failing_summary_that_names_tests_is_printed_and_rejected() {
    let fixture = Fixture::new();
    fixture.save(
        "ROOT  r\nHEAD  h\nPASS  fmt  (0.1s)\nFAIL  test\n      failed: core/tests/sqlite.rs::wal_refused\n      failed: +5 more in core/tests/sqlite.rs; 6 total\nPASS  typecheck  (1.0s)\n",
        "no",
    );
    let (_, text) = fixture.evidence(&[]);
    assert!(text.contains("FAIL  test\n      failed: core/tests/sqlite.rs::wal_refused\n"));
    assert_eq!(
        fixture.verdict(),
        "PREFLIGHT ON THE FINAL HEAD: NO (the saved preflight failed)"
    );
}

#[test]
fn a_path_skipped_fast_profile_step_is_not_accepted() {
    assert_eq!(
        verdict(
            "ROOT  r\nHEAD  h\nSKIP  ipc-contract  — no app or frontend path staged — fast-profile staged-path rule\nSKIP  typecheck  — no app or frontend path staged — fast-profile staged-path rule\n"
        ),
        "PREFLIGHT ON THE FINAL HEAD: NO (steps skipped: ipc-contract, typecheck)"
    );
}

const NARROWED: &str = "ROOT  r\nHEAD  h\nPASS  fmt  (0.1s)\nPASS  clippy  (0.1s)\nPASS  test  (0.1s)\nPASS  ipc-contract  (0.1s)\nPASS  api-surface  (0.1s)\nPASS  typecheck  (0.1s)\nPASS  frontend  (0.1s)\nPASS  other-platform  (0.1s)\nSKIP  test-workspace  — only paths that cannot affect test-workspace changed vs origin/main [diff-safe]\nSKIP  gui-smoke  — only paths that cannot affect gui-smoke changed vs origin/main [diff-safe]\n";

#[test]
fn diff_safe_skips_are_accepted_and_named() {
    assert_eq!(
        verdict(NARROWED),
        "PREFLIGHT ON THE FINAL HEAD: yes (diff-safe skips: test-workspace, gui-smoke)"
    );
}

#[test]
fn an_explicit_skip_of_a_required_step_still_voids_the_verdict() {
    assert_eq!(
        verdict(&format!("{NARROWED}SKIP  test  — --skip test\n")),
        "PREFLIGHT ON THE FINAL HEAD: NO (steps skipped: test)"
    );
}

#[test]
fn a_failed_step_voids_a_diff_narrowed_run() {
    assert_eq!(
        verdict(&format!("{NARROWED}FAIL  clippy\n")),
        "PREFLIGHT ON THE FINAL HEAD: NO (the saved preflight failed)"
    );
}

#[test]
fn a_missing_toolchain_skip_of_the_other_platform_step_is_named_not_accepted() {
    assert_eq!(
        verdict(
            "ROOT  r\nHEAD  h\nSKIP  other-platform  — target x86_64-pc-windows-gnu not installed — run `rustup target add x86_64-pc-windows-gnu`\n"
        ),
        "PREFLIGHT ON THE FINAL HEAD: NO (steps skipped: other-platform)"
    );
}

#[test]
fn a_diff_safe_skip_of_the_other_platform_step_is_accepted_and_named() {
    assert_eq!(
        verdict(&PASSING.replace(
            "PASS  other-platform  (0.1s)",
            "SKIP  other-platform  — only paths that cannot affect other-platform changed vs origin/main [diff-safe]"
        )),
        "PREFLIGHT ON THE FINAL HEAD: yes (diff-safe skips: other-platform)"
    );
}

#[test]
fn a_failed_other_platform_step_is_printed_and_rejected() {
    let fixture = Fixture::new();
    fixture.save(
        "ROOT  r\nHEAD  h\nPASS  fmt  (0.1s)\nFAIL  other-platform  — target x86_64-unknown-linux-gnu not installed — run `rustup target add x86_64-unknown-linux-gnu`\n",
        "no",
    );
    let (_, text) = fixture.evidence(&[]);
    assert!(text.contains("FAIL  other-platform  — target x86_64-unknown-linux-gnu not installed"));
    assert_eq!(
        fixture.verdict(),
        "PREFLIGHT ON THE FINAL HEAD: NO (the saved preflight failed)"
    );
}

#[test]
fn a_skipped_api_surface_step_is_refused_unless_it_is_diff_safe() {
    assert_eq!(
        verdict("ROOT  r\nHEAD  h\nSKIP  api-surface  — no registry cache offline\n"),
        "PREFLIGHT ON THE FINAL HEAD: NO (steps skipped: api-surface)"
    );

    assert_eq!(
        verdict(&PASSING.replace(
            "PASS  api-surface  (0.1s)",
            "SKIP  api-surface  — only paths that cannot affect api-surface changed vs origin/main [diff-safe]"
        )),
        "PREFLIGHT ON THE FINAL HEAD: yes (diff-safe skips: api-surface)"
    );
}

#[test]
fn an_explicit_skip_of_a_step_outside_the_required_list_voids_the_verdict() {
    assert_eq!(
        verdict(&format!(
            "{PASSING}SKIP  node-script-tests  — --skip node-script-tests\n"
        )),
        "PREFLIGHT ON THE FINAL HEAD: NO (steps skipped: node-script-tests)"
    );
}

#[test]
fn an_explicit_skip_of_deny_or_msrv_is_accepted() {
    assert_eq!(
        verdict(&format!(
            "{PASSING}SKIP  msrv  — --skip msrv\nSKIP  deny  — --skip deny\n"
        )),
        "PREFLIGHT ON THE FINAL HEAD: yes"
    );
}

#[test]
fn a_reasoned_skip_of_a_step_outside_the_required_list_is_accepted() {
    assert_eq!(
        verdict(&format!(
            "{PASSING}SKIP  mockdata  — no tools/mockdata/** or data/test_datasets/** change vs origin/main\n"
        )),
        "PREFLIGHT ON THE FINAL HEAD: yes"
    );
}

#[test]
fn a_summary_that_lacks_a_required_step_voids_the_verdict() {
    assert_eq!(
        verdict(&PASSING.replace("PASS  gui-smoke  (0.1s)\n", "")),
        "PREFLIGHT ON THE FINAL HEAD: NO (steps missing: gui-smoke)"
    );
}

#[test]
fn a_test_step_with_a_thread_count_counts_as_the_test_step() {
    assert_eq!(
        verdict(&PASSING.replace("PASS  test  (", "PASS  test (threads: 2)  (")),
        "PREFLIGHT ON THE FINAL HEAD: yes"
    );
}

#[test]
fn a_head_that_does_not_contain_origin_main_is_refused_with_the_fix() {
    let fixture = Fixture::new();
    let fork = fixture.rev("origin/main");
    let moved = fixture.advance_main(&["upstream"]);
    fixture.save(PASSING, "no");
    let run = fixture.output(&[]);
    let stdout = String::from_utf8_lossy(&run.stdout);
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(!run.status.success());
    assert!(stdout.is_empty(), "{stdout}");
    assert!(
        stderr.contains(&format!("origin/main {moved} is not an ancestor of HEAD")),
        "{stderr}"
    );
    assert!(
        stderr.contains("merge origin/main into the branch"),
        "{stderr}"
    );
    assert!(
        stderr.contains(&format!("HEAD contains {fork}")),
        "{stderr}"
    );
}

#[test]
fn a_preflight_base_that_lags_origin_main_is_written_as_base() {
    let fixture = Fixture::new();
    let preflight_base = fixture.rev("origin/main");
    fixture.save(PASSING, "no");
    let moved = fixture.advance_main(&["upstream"]);
    let run = fixture.output(&[]);
    let stdout = String::from_utf8_lossy(&run.stdout);
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(run.status.success(), "{stderr}");
    assert!(
        stdout.contains(&format!(
            "- Base: {preflight_base} (preflight base, origin/main {moved} not merged)"
        )),
        "{stdout}"
    );
    assert!(stdout.contains("- Base lag: 1 commits"), "{stdout}");
    assert!(
        stdout.contains("PREFLIGHT ON THE FINAL HEAD: yes"),
        "{stdout}"
    );
}

#[test]
fn thirty_commits_behind_with_an_empty_overlap_is_accepted() {
    let fixture = Fixture::changing("tooling/topic.txt");
    fixture.save(PASSING, "no");
    let files: Vec<String> = (0..30).map(|n| format!("tooling/main-{n}.txt")).collect();
    fixture.advance_main(&files.iter().map(String::as_str).collect::<Vec<_>>());
    let (_, text) = fixture.evidence(&[]);
    assert!(text.contains("\n- Base lag: 30 commits, 0 overlapping files"));
    assert_eq!(fixture.verdict(), "PREFLIGHT ON THE FINAL HEAD: yes");
}

#[test]
fn a_rust_overlap_needs_merge_check_and_then_passes() {
    let fixture = Fixture::changing("core/src/x.rs");
    fixture.save(PASSING, "no");
    fixture.advance_main(&["core/src/x.rs"]);
    let (_, text) = fixture.evidence(&[]);
    assert!(
        text.contains("1 overlapping files (.rs or manifest overlap: yes; merge-check passed: no)")
    );
    assert_eq!(
        fixture.verdict(),
        "PREFLIGHT ON THE FINAL HEAD: NO (overlap in core/src/x.rs; run cargo xtask merge-check)"
    );
    fixture.pass_merge_check();
    assert_eq!(fixture.verdict(), "PREFLIGHT ON THE FINAL HEAD: yes");
}

#[test]
fn a_merge_check_for_another_head_does_not_count() {
    let fixture = Fixture::changing("core/src/x.rs");
    fixture.save(PASSING, "no");
    fixture.advance_main(&["core/src/x.rs"]);
    fixture.pass_merge_check();
    commit_file(&fixture.root, "later");
    assert!(fixture
        .verdict()
        .starts_with("PREFLIGHT ON THE FINAL HEAD: NO (saved HEAD"));
}
