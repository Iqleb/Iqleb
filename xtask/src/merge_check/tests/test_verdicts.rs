use super::support::*;
use super::*;

fn test_planner(
    steps: &'static [&'static str],
) -> impl Fn(&Path, &str, &str) -> Result<TestPlan, String> {
    move |_, _, _| {
        Ok(TestPlan {
            steps: steps
                .iter()
                .map(|name| Step {
                    name,
                    args: Vec::new(),
                    retry: true,
                })
                .collect(),
            note: "tests: 1 modules selected".to_string(),
            complete: true,
        })
    }
}

#[test]
fn a_test_failing_only_on_the_merged_tree_is_introduced_and_one_failing_on_the_base_too_is_inherited(
) {
    let repo = Repo::new();
    commit_file(repo.path(), "tests.txt", "test shared::old ... FAILED\n");
    repo.publish_main();
    repo.branch_from_main("pr");
    commit_file(
        repo.path(),
        "tests.txt",
        "test shared::old ... FAILED\ntest mine::new ... FAILED\n",
    );
    let planner = test_planner(&["tests"]);

    let checked = check_with(
        repo.path(),
        "main",
        "HEAD",
        &[],
        Some(&planner),
        &file_runner,
    )
    .unwrap();

    let Checked::Done {
        findings: introduced,
        plan,
        ..
    } = checked
    else {
        panic!("unexpected conflict");
    };
    assert!(plan.is_some());
    assert_eq!(introduced.len(), 1);
    assert_eq!(introduced[0].step, "tests");
    assert_eq!(introduced[0].verdict, Verdict::Introduced);
    assert_eq!(introduced[0].keys, ["test mine::new"]);

    repo.checkout("main");
    repo.branch_from_main("same");
    commit_file(repo.path(), "other", "x");
    let checked = check_with(
        repo.path(),
        "main",
        "HEAD",
        &[],
        Some(&planner),
        &file_runner,
    )
    .unwrap();
    let found = findings(checked);
    assert_eq!(found[0].verdict, Verdict::Inherited);
    assert_eq!(found[0].keys, ["test shared::old"]);
}

#[test]
fn the_test_count_sums_the_result_lines_of_every_step_including_passing_ones() {
    let repo = Repo::new();
    repo.publish_main();
    repo.branch_from_main("pr");
    commit_file(repo.path(), "other", "x");
    let planner = test_planner(&["tests", "tests-targets"]);
    let runner = |_: &Path, step: &Step| Outcome {
        ok: true,
        output: format!("test result: ok. {} passed; 0 failed\n", step.name.len()),
    };

    let checked = check_with(repo.path(), "main", "HEAD", &[], Some(&planner), &runner).unwrap();

    let Checked::Done { ran, .. } = checked else {
        panic!("unexpected conflict");
    };
    assert_eq!(ran, "tests".len() + "tests-targets".len());
}

#[test]
fn an_incomplete_test_plan_makes_a_clean_run_exit_3_but_never_hides_an_introduced_failure() {
    let finding = |verdict| Finding {
        step: "tests",
        verdict,
        keys: Vec::new(),
        tail: Vec::new(),
        log: None,
    };

    assert_eq!(exit_code_with_plan(&[], true), 0);
    assert_eq!(exit_code_with_plan(&[], false), EXIT_ERROR);
    assert_eq!(
        exit_code_with_plan(&[finding(Verdict::Inherited)], false),
        EXIT_ERROR
    );
    assert_eq!(
        exit_code_with_plan(&[finding(Verdict::Introduced)], false),
        EXIT_INTRODUCED
    );
}
