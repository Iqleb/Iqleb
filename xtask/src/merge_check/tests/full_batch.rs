use std::cell::RefCell;

use super::support::*;
use super::*;

fn batch(args: &[&str]) -> Result<BatchArgs, String> {
    parse_batch(&owned(args))
}

fn full_args(heads: &[&str]) -> BatchArgs {
    BatchArgs {
        full: true,
        ..batch_args(heads)
    }
}

fn all_steps() -> Vec<Step> {
    let mut all = lint_steps();
    all.extend(full_steps());
    all
}

#[test]
fn full_flag_is_accepted_with_batch_and_refused_with_tests() {
    assert!(batch(&["--batch", "a", "--full"]).unwrap().full);
    assert!(!batch(&["--batch", "a"]).unwrap().full);
    assert!(batch(&["--batch", "a", "--full", "--tests"]).is_err());
    assert!(batch(&["--tests", "--batch", "a", "--full"]).is_err());
    assert!(parse_command(&owned(&["pr", "--full"])).is_err());
}

#[test]
fn full_steps_are_the_four_per_crate_test_commands() {
    let steps = full_steps();

    let names: Vec<&str> = steps.iter().map(|step| step.name).collect();
    assert_eq!(
        names,
        ["tests-core", "tests-image", "tests-cli", "tests-xtask"]
    );
    assert_eq!(
        steps[0].args,
        owned(&[
            "test",
            "-p",
            "iqleb-core",
            "--tests",
            "--locked",
            "--no-fail-fast"
        ])
    );
    assert_eq!(
        steps[1].args,
        owned(&["test", "-p", "iqleb-image", "--locked", "--no-fail-fast"])
    );
    assert_eq!(
        steps[2].args,
        owned(&["test", "-p", "iqleb-cli", "--locked", "--no-fail-fast"])
    );
    assert_eq!(steps[3].args, owned(XTASK_TEST_ARGS));
    assert!(steps
        .iter()
        .all(|step| !step.args.contains(&"--lib".to_string())));
}

#[test]
fn full_batch_runs_the_test_steps_after_the_lint_steps_and_times_each() {
    let repo = Repo::new();
    let a = branch(&repo, "a", "a.txt", "a");
    repo.publish_main();
    let seen = RefCell::new(Vec::new());
    let runner = |_: &Path, step: &Step| {
        seen.borrow_mut().push(step.name);
        Outcome {
            ok: true,
            output: String::new(),
        }
    };

    let (lines, code) = batch_report(
        repo.path(),
        &full_args(&["a"]),
        &all_steps(),
        None,
        &runner,
        &no_body,
    )
    .unwrap();

    assert_eq!(code, 0);
    assert_eq!(
        *seen.borrow(),
        [
            "fmt",
            "clippy",
            "tests-core",
            "tests-image",
            "tests-cli",
            "tests-xtask"
        ]
    );
    for name in [
        "fmt",
        "clippy",
        "tests-core",
        "tests-image",
        "tests-cli",
        "tests-xtask",
    ] {
        assert!(
            lines
                .iter()
                .any(|l| l.starts_with(&format!("PASS {name} (")) && l.ends_with("s)")),
            "{lines:?}"
        );
    }
    assert!(lines.contains(&"ok tests-xtask".to_string()));
    assert!(lines.contains(&format!("skipped by --full: {FULL_SKIPPED}")));
    assert!(lines
        .iter()
        .any(|l| l.starts_with("note: --full runs the whole per-crate test set")));
    assert!(FULL_SKIPPED.starts_with("fuzz_smoke_real"));
    assert!(!lines.iter().any(|l| l.contains("lint-class steps only")));
    assert!(lines.last().unwrap().ends_with(&format!("heads {a}, PASS")));
}

#[test]
fn a_failing_full_step_prints_fail_and_fails_the_batch() {
    let repo = Repo::new();
    branch(&repo, "a", "a.txt", "a");
    repo.publish_main();
    let runner = |dir: &Path, step: &Step| match step.name {
        "tests-cli" if dir.join("a.txt").exists() => Outcome {
            ok: false,
            output: "test cli::broken ... FAILED\n".to_string(),
        },
        _ => Outcome {
            ok: true,
            output: String::new(),
        },
    };

    let (lines, code) = batch_report(
        repo.path(),
        &full_args(&["a"]),
        &all_steps(),
        None,
        &runner,
        &no_body,
    )
    .unwrap();

    assert_eq!(code, EXIT_INTRODUCED);
    assert!(lines.iter().any(|l| l.starts_with("FAIL tests-cli (")));
    assert!(lines.iter().any(|l| l.starts_with("PASS tests-image (")));
    assert!(lines.last().unwrap().ends_with("FAIL tests-cli"));
}

#[test]
fn the_start_prints_the_base_and_how_far_each_head_is_behind() {
    let repo = Repo::new();
    let a = branch(&repo, "a", "a.txt", "a");
    repo.checkout("main");
    commit_file(repo.path(), "m1", "1");
    commit_file(repo.path(), "m2", "2");
    repo.publish_main();
    let b = branch(&repo, "b", "b.txt", "b");

    let (lines, _) = batch_report(
        repo.path(),
        &full_args(&["a", "b"]),
        &lint_steps(),
        None,
        &file_runner,
        &no_body,
    )
    .unwrap();

    let base8 = git_in(repo.path(), &["rev-parse", "--short=8", "origin/main"]);
    assert!(lines.contains(&format!("base {base8}")));
    assert!(lines.contains(&format!("{} behind origin/main: 2 commits", &a[..8])));
    assert!(lines.contains(&format!("{} behind origin/main: 0 commits", &b[..8])));
}

#[test]
fn only_heads_missing_locally_are_fetched() {
    let repo = Repo::new();
    let a = branch(&repo, "a", "a.txt", "a");
    let missing = "f".repeat(40);
    let seen = RefCell::new(Vec::new());
    let fetch = |args: &[&str]| {
        seen.borrow_mut().push(owned(args));
        Ok(())
    };

    fetch_missing_heads(repo.path(), &[a, missing.clone()], &fetch).unwrap();

    assert_eq!(
        *seen.borrow(),
        vec![owned(&["fetch", "--end-of-options", "origin", &missing])]
    );
}

#[test]
fn a_failed_head_fetch_stops_the_batch() {
    let repo = Repo::new();
    let missing = "f".repeat(40);
    let fetch = |_: &[&str]| Err("offline".to_string());

    assert_eq!(
        fetch_missing_heads(repo.path(), &[missing], &fetch),
        Err("offline".to_string())
    );
}
