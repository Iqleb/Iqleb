use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use sha2::{Digest, Sha256};

use crate::common::git::git;
use crate::common::{preflight_steps, stdout};

const TEST_LINE: &str = "PASS  test (threads: 4)  (3956.8s: build 60.0s, run 3896.8s)";
const CARRIED: &str =
    "PASS  test (threads: 4)  (3956.8s: build 60.0s, run 3896.8s)  [carried over]";
const YES: &str =
    "PREFLIGHT ON THE FINAL HEAD: yes (test result carried over from an earlier run of this head)";

fn rustc_version(dir: &Path) -> String {
    let output = Command::new("rustc")
        .arg("--version")
        .current_dir(dir)
        .stdin(Stdio::null())
        .output()
        .expect("run rustc");
    assert!(output.status.success());
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn with_field(record: &str, field: &str, value: Option<&str>) -> String {
    record
        .lines()
        .filter_map(|line| match line.strip_prefix(&format!("{field} ")) {
            Some(_) => value.map(|value| format!("{field} {value}\n")),
            None => Some(format!("{line}\n")),
        })
        .collect()
}

fn commit_file(root: &Path, name: &str) {
    let file = root.join(name);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, name).unwrap();
    git(root, &["add", name]);
    git(root, &["commit", "-q", "-m", name]);
}

struct Checkout {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

impl Checkout {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        std::fs::create_dir_all(root.join("xtask")).unwrap();
        git(&root, &["init", "-q", "-b", "main"]);
        commit_file(&root, "base");
        git(&root, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
        git(&root, &["checkout", "-q", "-b", "topic"]);
        commit_file(&root, "core/src/topic.rs");
        Self { _dir: dir, root }
    }

    fn state(&self, prefix: &str) -> PathBuf {
        let digest = Sha256::digest(self.root.to_string_lossy().as_bytes());
        let key: String = digest.iter().take(6).map(|b| format!("{b:02x}")).collect();
        self.root.join(".git").join(format!("{prefix}-{key}.txt"))
    }

    fn record(&self, dirty: &str, summary: &str) -> String {
        format!(
            "HEAD {}\nTREE {}\nBASE {}\nRUSTC {}\nDIRTY {dirty}\n---\n{summary}",
            git(&self.root, &["rev-parse", "HEAD"]),
            git(&self.root, &["rev-parse", "HEAD^{tree}"]),
            git(&self.root, &["rev-parse", "origin/main"]),
            rustc_version(&self.root),
        )
    }

    fn save(&self, record: &str) {
        std::fs::write(self.state("iqleb-preflight"), record).unwrap();
    }

    fn save_earlier(&self, record: &str) {
        std::fs::write(self.state("iqleb-carried-test"), record).unwrap();
    }

    fn xtask(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_xtask"))
            .args(args)
            .env("CARGO_MANIFEST_DIR", self.root.join("xtask"))
            .env("IQLEB_PREFLIGHT_MIN_FREE_GIB", "0")
            .env_remove("IQLEB_STAGED_INDEX")
            .env_remove("CARGO_TARGET_DIR")
            .env_remove("RUST_TEST_THREADS")
            .current_dir(&self.root)
            .stdin(Stdio::null())
            .output()
            .expect("run xtask")
    }

    fn preflight(&self, flags: &[&str]) -> Output {
        let steps = preflight_steps("FULL_STEPS");
        let mut args = vec!["preflight"];
        args.extend(flags);
        for step in steps.iter().filter(|step| *step != "test") {
            args.extend(["--skip", step.as_str()]);
        }
        self.xtask(&args)
    }

    fn verdict(&self) -> String {
        stdout(&self.xtask(&["pr-evidence"]))
            .lines()
            .find(|line| line.starts_with("PREFLIGHT ON THE FINAL HEAD: "))
            .expect("verdict line")
            .to_string()
    }
}

fn summary(test_line: &str) -> String {
    let others: String = [
        "fmt",
        "clippy",
        "ipc-contract",
        "api-surface",
        "typecheck",
        "frontend",
        "gui-smoke",
        "other-platform",
    ]
    .iter()
    .map(|step| format!("PASS  {step}  (0.1s)\n"))
    .collect();
    format!("ROOT  r\nHEAD  h\n{others}{test_line}\n")
}

fn flaky_summary(test_line: &str) -> String {
    format!("{}FAIL  node-script-tests\n", summary(test_line))
}

fn assert_ran(output: &Output, reason: &str) {
    let text = stdout(output);
    assert!(!output.status.success(), "{text}");
    assert!(text.contains("run   test (threads: 4)\n"), "{text}");
    assert!(!text.contains("[carried over]"), "{text}");
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(
        error.contains(&format!(
            "--carry-test not used, running the test step: {reason}"
        )),
        "{error}"
    );
}

#[test]
fn a_pass_on_the_same_head_tree_and_base_is_carried_over_and_kept_as_proof() {
    let checkout = Checkout::new();
    let earlier = checkout.record("no", &flaky_summary(TEST_LINE));
    checkout.save(&earlier);
    let output = checkout.preflight(&["--carry-test"]);
    let text = stdout(&output);
    assert!(output.status.success(), "{text}");
    assert!(!text.contains("run   test"), "{text}");
    assert!(text.lines().any(|line| line == CARRIED), "{text}");
    let kept = std::fs::read_to_string(checkout.state("iqleb-carried-test")).unwrap();
    assert_eq!(kept, earlier);
    let verdict = checkout.verdict();
    assert!(verdict.contains("NO (steps skipped: "), "{verdict}");
    checkout.save(&checkout.record("no", &summary(CARRIED)));
    for _ in 0..2 {
        let evidence = stdout(&checkout.xtask(&["pr-evidence"]));
        assert!(evidence.lines().any(|line| line == CARRIED), "{evidence}");
        assert!(evidence.lines().any(|line| line == YES), "{evidence}");
    }
    let kept = std::fs::read_to_string(checkout.state("iqleb-carried-test")).unwrap();
    assert_eq!(kept, earlier);
}

#[test]
fn a_third_run_carries_from_the_run_that_executed_the_tests() {
    let checkout = Checkout::new();
    let earlier = checkout.record("no", &flaky_summary(TEST_LINE));
    checkout.save(&earlier);
    for _ in 0..2 {
        let text = stdout(&checkout.preflight(&["--carry-test"]));
        assert!(text.lines().any(|line| line == CARRIED), "{text}");
        let kept = std::fs::read_to_string(checkout.state("iqleb-carried-test")).unwrap();
        assert_eq!(kept, earlier);
    }
}

#[test]
fn a_mark_that_points_only_to_another_mark_runs_the_test_step() {
    let checkout = Checkout::new();
    let carried = checkout.record("no", &flaky_summary(CARRIED));
    checkout.save(&carried);
    assert_ran(
        &checkout.preflight(&["--carry-test"]),
        "the carried result has no kept earlier run",
    );
    checkout.save(&carried);
    checkout.save_earlier(&carried);
    assert_ran(
        &checkout.preflight(&["--carry-test"]),
        "the saved preflight has no PASS of its own for test (threads: 4)",
    );
}

#[test]
fn a_kept_run_of_another_commit_is_neither_carried_nor_accepted() {
    let checkout = Checkout::new();
    let stale = checkout.record("no", &flaky_summary(TEST_LINE));
    let old = git(&checkout.root, &["rev-parse", "HEAD"]);
    commit_file(&checkout.root, "core/src/later.rs");
    checkout.save_earlier(&stale);
    checkout.save(&checkout.record("no", &summary(CARRIED)));
    assert!(checkout.verdict().contains("NO (no earlier run proves"));
    assert_ran(
        &checkout.preflight(&["--carry-test"]),
        &format!("saved HEAD {old}, current HEAD "),
    );
}

#[test]
fn a_full_run_that_carries_nothing_discards_the_kept_run() {
    let checkout = Checkout::new();
    checkout.save(&checkout.record("no", &flaky_summary(TEST_LINE)));
    checkout.preflight(&["--carry-test"]);
    assert!(checkout.state("iqleb-carried-test").exists());
    checkout.preflight(&[]);
    assert!(!checkout.state("iqleb-carried-test").exists());
}

#[test]
fn a_saved_run_without_a_compiler_version_runs_the_test_step() {
    let checkout = Checkout::new();
    let record = checkout.record("no", &flaky_summary(TEST_LINE));
    checkout.save(&with_field(&record, "RUSTC", None));
    assert_ran(
        &checkout.preflight(&["--carry-test"]),
        "saved RUSTC (unavailable), current RUSTC rustc ",
    );
}

#[test]
fn the_test_step_runs_without_the_flag() {
    let checkout = Checkout::new();
    checkout.save(&checkout.record("no", &flaky_summary(TEST_LINE)));
    let text = stdout(&checkout.preflight(&[]));
    assert!(text.contains("run   test (threads: 4)\n"), "{text}");
    assert!(!text.contains("[carried over]"), "{text}");
}

#[test]
fn another_head_tree_base_or_compiler_runs_the_test_step() {
    for field in ["HEAD", "TREE", "BASE", "RUSTC"] {
        let checkout = Checkout::new();
        let other = "0".repeat(40);
        let record = checkout.record("no", &flaky_summary(TEST_LINE));
        checkout.save(&with_field(&record, field, Some(&other)));
        assert_ran(
            &checkout.preflight(&["--carry-test"]),
            &format!("saved {field} {other}, current {field} "),
        );
    }
}

#[test]
fn a_dirty_tree_in_either_run_runs_the_test_step() {
    let checkout = Checkout::new();
    checkout.save(&checkout.record("yes", &flaky_summary(TEST_LINE)));
    assert_ran(
        &checkout.preflight(&["--carry-test"]),
        "the saved preflight ran on a dirty tree",
    );
    checkout.save(&checkout.record("no", &flaky_summary(TEST_LINE)));
    std::fs::write(checkout.root.join("scratch"), "x").unwrap();
    assert_ran(
        &checkout.preflight(&["--carry-test"]),
        "the working tree is dirty",
    );
}

#[test]
fn a_saved_result_that_is_not_a_pass_of_its_own_runs_the_test_step() {
    for line in [
        "FAIL  test (threads: 4)",
        "SKIP  test (threads: 4)  — --skip test",
        "PASS  test (threads: 2)  (0.1s)",
    ] {
        let checkout = Checkout::new();
        checkout.save(&checkout.record("no", &flaky_summary(line)));
        assert_ran(
            &checkout.preflight(&["--carry-test"]),
            "the saved preflight has no PASS of its own for test (threads: 4)",
        );
    }
}

#[test]
fn a_missing_record_another_scope_or_moved_only_runs_the_test_step() {
    let checkout = Checkout::new();
    assert_ran(&checkout.preflight(&["--carry-test"]), "no saved preflight");
    checkout.save(&checkout.record(
        "no",
        &flaky_summary(&format!(
            "SKIP  test-workspace  — only paths that cannot affect test-workspace changed vs origin/main [diff-safe]\n{TEST_LINE}"
        )),
    ));
    assert_ran(
        &checkout.preflight(&["--carry-test"]),
        "the saved preflight ran another test scope",
    );
    checkout.save(&checkout.record(
        "no",
        &flaky_summary(&format!(
            "PASS  test: moved-only [proof aaaaaaaaaaaa]  (300.0s)\n{TEST_LINE}"
        )),
    ));
    assert_ran(
        &checkout.preflight(&["--carry-test"]),
        "the saved preflight ran another test scope",
    );
    checkout.save(&checkout.record("no", &flaky_summary(TEST_LINE)));
    assert_ran(
        &checkout.preflight(&["--carry-test", "--moved-only", "missing"]),
        "--moved-only replaces the test step",
    );
}

#[test]
fn a_saved_full_scope_is_not_carried_into_a_narrowed_run() {
    let checkout = Checkout::new();
    git(&checkout.root, &["rm", "-q", "core/src/topic.rs"]);
    commit_file(&checkout.root, "docs/ci.md");
    checkout.save(&checkout.record("no", &flaky_summary(TEST_LINE)));
    assert_ran(
        &checkout.preflight(&["--carry-test"]),
        "the saved preflight ran another test scope",
    );
}

#[test]
fn the_fast_profile_refuses_the_flag() {
    let output = Checkout::new().xtask(&["preflight", "--profile", "fast", "--carry-test"]);
    assert!(!output.status.success());
    let error = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(
        error.contains("--carry-test requires the full profile"),
        "{error}"
    );
}

#[test]
fn evidence_refuses_a_carried_line_that_no_earlier_run_proves() {
    let checkout = Checkout::new();
    checkout.save(&checkout.record("no", &summary(CARRIED)));
    let refused = format!(
        "PREFLIGHT ON THE FINAL HEAD: NO (no earlier run proves the carried line: {TEST_LINE})"
    );
    assert_eq!(checkout.verdict(), refused);
    let proof = checkout.record("no", &flaky_summary(TEST_LINE));
    let other = "0".repeat(40);
    let replaced = |field: &str| with_field(&proof, field, Some(&other));
    for record in [
        replaced("HEAD"),
        replaced("TREE"),
        replaced("BASE"),
        replaced("RUSTC"),
        with_field(&proof, "RUSTC", None),
        checkout.record("yes", &flaky_summary(TEST_LINE)),
        checkout.record("no", &flaky_summary("FAIL  test (threads: 4)")),
        checkout.record("no", &flaky_summary("PASS  test (threads: 4)  (1.0s)")),
        checkout.record("no", &flaky_summary(CARRIED)),
    ] {
        checkout.save_earlier(&record);
        assert_eq!(checkout.verdict(), refused, "{record}");
    }
    checkout.save_earlier(&proof);
    assert_eq!(checkout.verdict(), YES);
}

#[test]
fn evidence_refuses_a_mark_on_a_line_the_kept_run_also_carried() {
    let checkout = Checkout::new();
    checkout.save(&checkout.record("no", &summary(&format!("{CARRIED}  [carried over]"))));
    checkout.save_earlier(&checkout.record("no", &flaky_summary(CARRIED)));
    assert_eq!(
        checkout.verdict(),
        format!(
            "PREFLIGHT ON THE FINAL HEAD: NO (no earlier run proves the carried line: {CARRIED})"
        )
    );
}

#[test]
fn evidence_refuses_a_carried_line_of_any_other_step() {
    let checkout = Checkout::new();
    let carried = summary(TEST_LINE).replace(
        "PASS  clippy  (0.1s)",
        "PASS  clippy  (0.1s)  [carried over]",
    );
    checkout.save(&checkout.record("no", &carried));
    checkout.save_earlier(&checkout.record("no", &flaky_summary(TEST_LINE)));
    assert_eq!(
        checkout.verdict(),
        "PREFLIGHT ON THE FINAL HEAD: NO (no earlier run proves the carried line: PASS  clippy  (0.1s))"
    );
}
