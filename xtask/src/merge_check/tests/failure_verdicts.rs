use super::support::*;
use super::*;

fn diag_code(message: &str, file: &str, line: u32, code: &str) -> String {
    format!("warning: {message}\n --> {file}:{line}:5\n  |\n{line} |     {code}\n  |     ^^^\n")
}

#[test]
fn lint_added_by_the_branch_is_introduced_and_main_having_moved_is_merged_in() {
    let repo = diverged(
        ("clippy.txt", &diag("useless format", "a.rs", 3)),
        ("moved", "moved"),
    );
    let head = git_in(repo.path(), &["rev-parse", "HEAD"]);

    let seen = std::cell::RefCell::new(Vec::new());
    let runner = |dir: &Path, step: &Step| {
        seen.borrow_mut().push(dir.join("moved").exists());
        file_runner(dir, step)
    };
    let checked = check(repo.path(), "main", "HEAD", &lint_steps(), &runner).unwrap();
    let Checked::Done {
        base_sha,
        head_sha,
        tree,
        findings,
        ..
    } = checked
    else {
        panic!("unexpected conflict");
    };

    assert_eq!(base_sha, git_in(repo.path(), &["rev-parse", "main"]));
    assert_eq!(head_sha, head);
    assert!(!tree.is_empty());
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].step, "clippy");
    assert_eq!(findings[0].verdict, Verdict::Introduced);
    assert_eq!(findings[0].keys, ["warning: useless format @ a.rs"]);
    assert!(seen.borrow().iter().take(2).all(|moved| *moved));
    assert_untouched(&repo, "pr", &head);
}

#[test]
fn clean_branch_on_clean_main_has_no_findings() {
    let repo = Repo::new();
    repo.publish_main();
    repo.branch_from_main("pr");
    commit_file(repo.path(), "feature", "x");
    let head = git_in(repo.path(), &["rev-parse", "HEAD"]);

    assert!(findings(run_check(&repo, "HEAD")).is_empty());
    assert_untouched(&repo, "pr", &head);
}

#[test]
fn lint_already_on_main_is_inherited_for_a_clean_branch() {
    let repo = diverged(
        ("feature", "x"),
        ("clippy.txt", &diag("useless format", "a.rs", 3)),
    );

    let found = findings(run_check(&repo, "HEAD"));

    assert_eq!(found.len(), 1);
    assert_eq!(found[0].verdict, Verdict::Inherited);
    assert_eq!(found[0].keys, ["warning: useless format @ a.rs"]);
}

#[test]
fn second_lint_on_top_of_an_inherited_one_is_introduced_with_only_the_new_key() {
    let repo = Repo::new();
    repo.branch_from_main("pr");
    repo.checkout("main");
    commit_file(
        repo.path(),
        "clippy.txt",
        &diag("useless format", "a.rs", 3),
    );
    repo.publish_main();
    repo.checkout("pr");
    let both = format!(
        "{}{}",
        diag("useless format", "a.rs", 3),
        diag("needless return", "b.rs", 9)
    );
    commit_file(repo.path(), "clippy.txt", &both);
    git_in(repo.path(), &["merge", "-q", "-X", "ours", "main"]);

    let found = findings(run_check(&repo, "HEAD"));

    assert_eq!(found.len(), 1);
    assert_eq!(found[0].verdict, Verdict::Introduced);
    assert_eq!(found[0].keys, ["warning: needless return @ b.rs"]);
}

#[test]
fn merged_failure_with_no_parsable_output_is_introduced_when_the_base_passes() {
    let repo = diverged(("merged-only", "x"), ("moved", "x"));
    let runner = |dir: &Path, _: &Step| Outcome {
        ok: !dir.join("merged-only").exists(),
        output: "boom".to_string(),
    };

    let checked = check(repo.path(), "main", "HEAD", &lint_steps(), &runner).unwrap();

    let found = findings(checked);
    assert_eq!(found.len(), 2);
    assert!(found.iter().all(|f| f.verdict == Verdict::Introduced));
}

#[test]
fn unparsable_failure_on_a_base_that_also_fails_is_introduced() {
    let (verdict, keys) = classify("boom", Some("boom"));

    assert_eq!(verdict, Verdict::Introduced);
    assert!(keys.is_empty());
}

#[test]
fn spanless_error_next_to_an_inherited_lint_is_introduced() {
    let base = diag("useless format", "a.rs", 3);
    let merged = format!("{base}error: failed to run custom build command for `bench v0.1.0`\n");

    let (verdict, keys) = classify(&merged, Some(&base));

    assert_eq!(verdict, Verdict::Introduced);
    assert_eq!(
        keys,
        ["error: failed to run custom build command for `bench v0.1.0`"]
    );
}

#[test]
fn fixing_one_lint_and_adding_the_same_lint_elsewhere_in_the_file_is_introduced() {
    let base = diag_code("useless format", "a.rs", 3, "let _ = format!(\"a\");");
    let merged = diag_code("useless format", "a.rs", 3, "let _ = format!(\"b\");");

    let (verdict, _) = classify(&merged, Some(&base));

    assert_eq!(verdict, Verdict::Introduced);
}

#[test]
fn same_source_line_moved_to_another_line_number_stays_inherited() {
    let base = diag_code("useless format", "a.rs", 3, "let _ = format!(\"a\");");
    let merged = diag_code("useless format", "a.rs", 90, "let _ = format!(\"a\");");

    let (verdict, keys) = classify(&merged, Some(&base));

    assert_eq!(verdict, Verdict::Inherited);
    assert_eq!(
        keys,
        ["warning: useless format @ a.rs | let _ = format!(\"a\");"]
    );
}

#[test]
fn a_new_rustfmt_hunk_in_a_file_that_already_had_one_is_introduced() {
    let base = "Diff in /w/a.rs:12:\n fn x() {\n-    old\n+    new\n";
    let merged = "Diff in /w/a.rs:12:\n fn x() {\n-    other\n+    new\n";

    assert_eq!(classify(merged, Some(base)).0, Verdict::Introduced);
    assert_eq!(classify(base, Some(base)).0, Verdict::Inherited);
}

#[test]
fn failure_present_only_in_the_merged_tree_is_introduced_even_without_parsable_output() {
    let (verdict, keys) = classify("boom", None);

    assert_eq!(verdict, Verdict::Introduced);
    assert!(keys.is_empty());
}

#[test]
fn line_shift_in_the_same_file_stays_inherited() {
    let (verdict, keys) = classify(
        &diag("useless format", "a.rs", 40),
        Some(&diag("useless format", "a.rs", 3)),
    );

    assert_eq!(verdict, Verdict::Inherited);
    assert_eq!(keys, ["warning: useless format @ a.rs"]);
}

#[test]
fn same_lint_in_another_file_is_introduced() {
    let (verdict, keys) = classify(
        &diag("useless format", "b.rs", 3),
        Some(&diag("useless format", "a.rs", 3)),
    );

    assert_eq!(verdict, Verdict::Introduced);
    assert_eq!(keys, ["warning: useless format @ b.rs"]);
}

#[test]
fn extra_occurrence_of_an_inherited_lint_in_the_same_file_is_introduced() {
    let merged = format!(
        "{}{}",
        diag("useless format", "a.rs", 3),
        diag("useless format", "a.rs", 30)
    );

    let (verdict, keys) = classify(&merged, Some(&diag("useless format", "a.rs", 3)));

    assert_eq!(verdict, Verdict::Introduced);
    assert_eq!(keys, ["warning: useless format @ a.rs"]);
}

#[test]
fn passing_base_that_prints_the_same_diagnostic_does_not_make_it_inherited() {
    let repo = diverged(("merged-only", "x"), ("moved", "x"));
    let runner = |dir: &Path, _: &Step| Outcome {
        ok: !dir.join("merged-only").exists(),
        output: diag("useless format", "a.rs", 3),
    };

    let found = findings(check(repo.path(), "main", "HEAD", &lint_steps(), &runner).unwrap());

    assert!(found.iter().all(|f| f.verdict == Verdict::Introduced));
    assert_eq!(found.len(), 2);
}

#[test]
fn two_failing_units_classify_identically_on_every_run() {
    let repo = diverged(
        ("feature", "x"),
        ("clippy.txt", &diag("mc_a", "unit_a/src/lib.rs", 3)),
    );
    let both = format!(
        "{}{}",
        diag("mc_a", "unit_a/src/lib.rs", 3),
        diag("mc_b", "unit_b/src/lib.rs", 4)
    );
    commit_file(repo.path(), "clippy.txt", &both);
    git_in(repo.path(), &["merge", "-q", "-X", "ours", "main"]);

    let first = format!("{:?}", findings(run_check(&repo, "HEAD")));
    let second = format!("{:?}", findings(run_check(&repo, "HEAD")));

    assert_eq!(first, second);
    assert!(first.contains("Introduced"), "{first}");
    assert!(first.contains("mc_b"), "{first}");
    assert!(!first.contains("Inherited"), "{first}");
}

const SHARED_FAILURE: &str = "\
running 1 test
test shared ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     Running tests/a_shared.rs (target/debug/deps/a_shared-b51a3ae7a11b5f36)
error: test failed, to rerun pass `--test a_shared`
";

fn crashed_beside_shared(ending: &str) -> String {
    format!(
        "{SHARED_FAILURE}     Running tests/b_crash.rs (target/debug/deps/b_crash-70f375d842924474)\nerror: test failed, to rerun pass `--test b_crash`\n\nCaused by:\n  process didn't exit successfully: `/w/target/debug/deps/b_crash-70f375d842924474` ({ending})\nerror: 2 targets failed:\n    `--test a_shared`\n    `--test b_crash`\ncargo exit code: 101\n"
    )
}

fn base_with_shared_failure() -> String {
    format!(
        "{SHARED_FAILURE}error: 1 target failed:\n    `--test a_shared`\ncargo exit code: 101\n"
    )
}

fn assert_unnamed_is_introduced(merged: &str) {
    let base = base_with_shared_failure();

    let (verdict, keys) = classify(merged, Some(&base));

    assert_eq!(verdict, Verdict::Introduced);
    assert_eq!(keys, ["a test run failed beyond its named FAILED lines"]);
}

#[test]
fn a_binary_killed_by_a_signal_beside_a_shared_failure_is_introduced() {
    assert_unnamed_is_introduced(&crashed_beside_shared(
        "signal: 6, SIGABRT: process abort signal",
    ));
}

#[test]
fn a_binary_with_another_exit_status_beside_a_shared_failure_is_introduced() {
    assert_unnamed_is_introduced(&crashed_beside_shared("exit status: 3"));
}

#[test]
fn a_binary_that_aborts_after_printing_the_shared_failure_is_introduced() {
    assert_unnamed_is_introduced(&format!(
        "{SHARED_FAILURE}\nCaused by:\n  process didn't exit successfully: `/w/a_shared` (signal: 6, SIGABRT: process abort signal)\ncargo exit code: 101\n"
    ));
}

#[test]
fn a_cargo_run_killed_after_the_shared_failure_is_introduced() {
    assert_unnamed_is_introduced(&format!(
        "{SHARED_FAILURE}running 40 tests\ncargo exit code: none (killed by a signal)\n"
    ));
}

#[test]
fn a_shared_named_failure_alone_stays_inherited() {
    let base = base_with_shared_failure();

    let (verdict, keys) = classify(&base, Some(&base));

    assert_eq!(verdict, Verdict::Inherited);
    assert_eq!(keys, ["test shared"]);
}

#[test]
fn shared_formatter_drift_with_its_own_exit_code_stays_inherited() {
    let drift = "Diff in /w/a.rs:12:\n fn x() {\n-    old\n+    new\ncargo exit code: 1\n";

    assert_eq!(classify(drift, Some(drift)).0, Verdict::Inherited);
}

#[test]
fn a_cargo_run_killed_before_any_binary_started_beside_a_shared_warning_is_introduced() {
    let base = diag("useless format", "a.rs", 3);
    let merged = format!("{base}cargo exit code: none (killed by a signal)\n");

    let (verdict, keys) = classify(&merged, Some(&base));

    assert_eq!(verdict, Verdict::Introduced);
    assert_eq!(keys, ["a test run failed beyond its named FAILED lines"]);
}

#[test]
fn a_terminated_cargo_is_seen_by_the_running_line_alone() {
    let base = "test shared ... FAILED\ncargo exit code: 101\n";
    let merged = "running 40 tests\ntest shared ... FAILED\ncargo exit code: 1\n";

    assert_eq!(classify(merged, Some(base)).0, Verdict::Introduced);
}

#[test]
fn a_binary_that_never_started_its_tests_is_seen_by_the_rerun_line_alone() {
    let base = diag("useless format", "a.rs", 3);
    let merged = format!("{base}error: test failed, to rerun pass `--test plain`\n\nCaused by:\n  process didn't exit successfully: `/w/plain` (signal: 11, SIGSEGV)\ncargo exit code: 101\n");

    assert_eq!(classify(&merged, Some(&base)).0, Verdict::Introduced);
}
