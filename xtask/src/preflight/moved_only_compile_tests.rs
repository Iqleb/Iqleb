use super::moved_only::run_compile;
use super::summary::print_summary;
use super::tests::git_fixture::{git_in, saved_summary};
use super::{Outcome, Profile, StepResult, FULL_TEST_ARGS};
use std::cell::RefCell;

const REASON: &str = "moved-only [proof aaaaaaaaaaaa]";

fn run(outcome: Result<(), String>) -> (Vec<StepResult>, Vec<Vec<String>>) {
    let calls = RefCell::new(Vec::new());
    let mut results = Vec::new();
    run_compile(&mut results, REASON, |args| {
        calls
            .borrow_mut()
            .push(args.iter().map(|arg| arg.to_string()).collect());
        outcome
    });
    (results, calls.into_inner())
}

#[test]
fn the_compile_uses_the_full_test_flags_with_no_run() {
    let (_, calls) = run(Ok(()));
    let args = &calls[0];
    assert_eq!(args[..FULL_TEST_ARGS.len()], *FULL_TEST_ARGS);
    assert_eq!(args.last(), Some(&"--no-run".to_string()));
    assert_eq!(args.len(), FULL_TEST_ARGS.len() + 1);
}

#[test]
fn a_clean_compile_passes_under_the_moved_only_step_name() {
    let (results, calls) = run(Ok(()));
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].name, format!("test: {REASON}"));
    assert!(matches!(results[0].outcome, Outcome::Pass));
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].last().map(String::as_str), Some("--no-run"));
}

#[test]
fn a_failed_compile_fails_the_step() {
    let (results, _) = run(Err("error[E0425]".to_string()));
    assert_eq!(results[0].name, format!("test: {REASON}"));
    assert!(matches!(results[0].outcome, Outcome::Fail));
}

#[test]
fn the_summary_prints_the_moved_only_line() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let git = |args: &[&str]| git_in(root, args);
    git(&["init", "-q"]);
    git(&["commit", "-q", "--allow-empty", "-m", "c"]);
    let (results, _) = run(Ok(()));
    print_summary(
        Profile::Full,
        root,
        "aaaaaaaaaaaa",
        "(unavailable)",
        &results,
    );
    let text = saved_summary(root);
    assert!(text.contains(&format!("PASS  test: {REASON}  (")));
}
