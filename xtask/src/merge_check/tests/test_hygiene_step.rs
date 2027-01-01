use super::support::*;
use super::*;

const REAL_SCRIPT: &str = include_str!("../../../../scripts/ci/test-hygiene.mjs");

fn wall_clock_test() -> String {
    [
        "#[test]
fn finishes() {
    let started = std::time::Instant",
        "::now();
    assert!(started.elap",
        "sed() < std::time::Duration::from_secs(20));
}
",
    ]
    .concat()
}

fn names(full: bool, base: &str) -> Vec<&'static str> {
    batch_steps(full, base)
        .iter()
        .map(|step| step.name)
        .collect()
}

fn real_hygiene_repo() -> Repo {
    let repo = Repo::new();
    commit_file(repo.path(), "scripts/ci/test-hygiene.mjs", REAL_SCRIPT);
    repo.publish_main();
    repo
}

fn run_real(repo: &Repo, heads: &[&str]) -> (Vec<String>, u8) {
    let target = tempfile::tempdir().unwrap();
    batch_report(
        repo.path(),
        &batch_args(heads),
        &[test_hygiene_step("main")],
        None,
        &|dir: &Path, step: &Step| cargo_step(dir, target.path(), step),
        &no_body,
    )
    .unwrap()
}

#[test]
fn the_step_runs_the_preflight_full_flags_against_the_batch_base() {
    let step = test_hygiene_step("release");

    assert_eq!(step.name, "test-hygiene");
    assert!(!step.retry);
    assert_eq!(
        step.args,
        owned(&["scripts/ci/test-hygiene.mjs", "--base", "origin/release"])
    );
    assert_eq!(
        step.args[..2],
        TEST_HYGIENE_FULL_ARGS[..2]
            .iter()
            .map(|a| a.to_string())
            .collect::<Vec<_>>()
    );
}

#[test]
fn the_batch_plan_has_the_step_after_the_lint_steps_with_and_without_full() {
    let lint: Vec<&str> = steps().iter().map(|step| step.name).collect();
    let plain = names(false, "main");

    assert_eq!(plain[..lint.len()], lint[..]);
    assert_eq!(plain[lint.len()..], ["test-hygiene"]);
    assert_eq!(
        names(true, "main")[lint.len()..],
        [
            "test-hygiene",
            "tests-core",
            "tests-image",
            "tests-cli",
            "tests-xtask"
        ]
    );
}

#[test]
fn the_single_head_plan_does_not_run_the_step() {
    assert!(!steps().iter().any(|step| step.name == "test-hygiene"));
}

#[test]
fn findings_become_one_key_per_line_without_the_cargo_summary_noise() {
    let step = test_hygiene_step("main");
    let output = "core/tests/a.rs:3: wall-clock: first finding\n\ncli/tests/b.rs:9: platform: second finding\n";

    let keys = failure_keys(&step_output(&step, Path::new("/w"), output));

    assert_eq!(
        keys,
        [
            "error: test-hygiene: core/tests/a.rs:3: wall-clock: first finding",
            "error: test-hygiene: cli/tests/b.rs:9: platform: second finding",
        ]
    );
}

#[test]
fn the_step_is_run_by_node_not_cargo() {
    let target = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let node = Step {
        name: TEST_HYGIENE_STEP,
        args: owned(&["-e", "console.log('x:1: wall-clock: y'); process.exit(1)"]),
        retry: false,
    };

    let outcome = cargo_step(dir.path(), target.path(), &node);

    assert!(!outcome.ok);
    assert_eq!(outcome.output, "x:1: wall-clock: y\n");
}

#[test]
fn a_clean_batch_prints_pass_with_a_timing_and_ok() {
    let repo = real_hygiene_repo();
    let a = branch(
        &repo,
        "a",
        "core/tests/ok.rs",
        "#[test]\nfn fine() {\n    assert_eq!(1, 1);\n}\n",
    );
    repo.publish_main();

    let (lines, code) = run_real(&repo, &["a"]);

    assert_eq!(code, 0);
    assert!(lines
        .iter()
        .any(|l| l.starts_with("PASS test-hygiene (") && l.ends_with("s)")));
    assert!(lines.contains(&"ok test-hygiene".to_string()));
    assert!(lines.last().unwrap().ends_with(&format!("heads {a}, PASS")));
}

#[test]
fn an_added_wall_clock_assertion_fails_the_batch_naming_the_line() {
    let repo = real_hygiene_repo();
    branch(&repo, "a", "core/tests/slow.rs", &wall_clock_test());
    repo.publish_main();

    let (lines, code) = run_real(&repo, &["a"]);

    assert_eq!(code, EXIT_INTRODUCED);
    assert!(lines.iter().any(|l| l.starts_with("FAIL test-hygiene (")));
    assert!(lines.contains(&"introduced test-hygiene".to_string()));
    assert!(lines
        .iter()
        .any(|l| l.starts_with("  error: test-hygiene: core/tests/slow.rs:4: wall-clock:")));
    assert!(lines.last().unwrap().ends_with("FAIL test-hygiene"));
}

#[test]
fn the_merged_tree_is_checked_so_a_clean_head_beside_a_bad_one_still_fails() {
    let repo = real_hygiene_repo();
    branch(&repo, "a", "notes/a.txt", "a");
    branch(&repo, "b", "core/tests/slow.rs", &wall_clock_test());
    repo.publish_main();

    let (lines, code) = run_real(&repo, &["a", "b"]);

    assert_eq!(code, EXIT_INTRODUCED);
    assert!(lines.last().unwrap().ends_with("FAIL test-hygiene"));
}
