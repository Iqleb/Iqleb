use super::support::*;
use super::*;

const BUILD_FAILURE: &str =
    "   Compiling iqleb-core v0.1.0\nerror: could not compile `iqleb-core` (lib)\ncargo exit status: 101\n";

#[test]
fn a_test_step_failing_without_test_result_lines_names_the_step_its_tail_and_a_log() {
    let repo = Repo::new();
    repo.publish_main();
    repo.branch_from_main("pr");
    commit_file(repo.path(), "broken", "x");
    let step = Step {
        name: "tests-deps",
        args: Vec::new(),
        retry: true,
    };
    let planned = step.clone();
    let planner = move |_: &Path, _: &str, _: &str| {
        Ok(TestPlan {
            steps: vec![planned.clone()],
            note: "tests: whole workspace (dependency change)".to_string(),
            complete: true,
        })
    };
    let runner = |dir: &Path, _: &Step| Outcome {
        ok: !dir.join("broken").exists(),
        output: BUILD_FAILURE.to_string(),
    };

    let found =
        findings(check_with(repo.path(), "main", "HEAD", &[], Some(&planner), &runner).unwrap());
    let lines = finding_lines(&[step], &found);

    assert_eq!(lines[0], "introduced tests-deps");
    assert!(lines.contains(&"  error: could not compile `iqleb-core` (lib)".to_string()));
    assert!(lines.contains(&"  cargo exit status: 101".to_string()));
    let log = lines
        .iter()
        .find_map(|line| line.strip_prefix("  log: "))
        .expect("a log line");
    assert!(std::fs::read_to_string(log)
        .unwrap()
        .contains(BUILD_FAILURE));
}

#[test]
fn the_tail_keeps_the_last_twenty_non_blank_lines() {
    let output: String = (1..=30).map(|n| format!("line {n}\n\n")).collect();

    let tail = output_tail(&output);

    assert_eq!(tail.len(), TAIL_LINES);
    assert_eq!(tail[0], "line 11");
    assert_eq!(tail[TAIL_LINES - 1], "line 30");
    assert_eq!(output_tail("only\n"), ["only"]);
}

#[test]
fn only_a_failing_cargo_command_ends_its_output_with_the_exit_code() {
    let dir = tempfile::tempdir().unwrap();

    let failed = run_cargo(
        dir.path(),
        dir.path(),
        &["--no-such-flag-for-merge-check".to_string()],
    );

    assert!(!failed.ok);
    assert!(
        failed.output.ends_with("cargo exit code: 1\n"),
        "{}",
        failed.output
    );
    let passed = run_cargo(dir.path(), dir.path(), &["--version".to_string()]);
    assert!(passed.ok);
    assert!(
        !passed.output.contains("cargo exit code"),
        "{}",
        passed.output
    );
}

#[test]
fn a_silent_generator_failure_is_not_keyed_by_the_exit_code_line() {
    let output = "cargo exit code: 1\n";

    let keyed = step_output(&step("ipc-contract", Vec::new()), Path::new("/x"), output);

    assert_eq!(keyed, output);
    assert_eq!(classify(&keyed, Some(&keyed)).0, Verdict::Introduced);
}
