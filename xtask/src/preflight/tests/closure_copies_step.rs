use super::super::closure_copies_step::{
    after_pass, around_test, check_args, executable, host_skip, locate_args, record, run,
    MAX_FUNCTIONS, NOT_BUILT, STEP, TARGET,
};
use super::*;
use std::cell::RefCell;
use std::path::Path;

fn artifact(package_id: &str, target: &str, executable: Option<&str>) -> String {
    serde_json::json!({
        "reason": "compiler-artifact",
        "package_id": package_id,
        "target": { "name": target },
        "executable": executable,
    })
    .to_string()
}

fn outcomes(results: &[StepResult]) -> Vec<(String, String)> {
    results
        .iter()
        .map(|result| {
            let outcome = match &result.outcome {
                Outcome::Pass => "pass".to_string(),
                Outcome::Fail => "fail".to_string(),
                Outcome::Blocked(reason) => format!("blocked: {reason}"),
                Outcome::Carried(line) => format!("carried: {line}"),
                Outcome::Skip(reason) => format!("skip: {reason}"),
            };
            (result.name.clone(), outcome)
        })
        .collect()
}

#[test]
fn the_step_is_in_the_full_profile() {
    assert!(Profile::Full.steps().contains(&STEP));
}

#[test]
fn the_step_runs_off_windows_and_skips_on_a_windows_host_with_its_reason() {
    assert_eq!(host_skip(false), None);
    assert!(host_skip(true)
        .unwrap()
        .starts_with("not on a Windows host"));
}

#[test]
fn the_step_reads_the_binary_of_the_first_heavy_pass_with_the_same_arguments() {
    assert!(HEAVY_TEST_PASSES[0].contains(&TARGET));
    assert_eq!(
        locate_args(),
        [
            heavy_test_pass_args(&[TARGET]),
            vec!["--message-format=json"]
        ]
        .concat()
    );
}

#[test]
fn the_executable_is_the_one_of_the_iqleb_core_integration_target() {
    let core = "path+file:///w/core#iqleb-core@0.1.0";
    let messages = [
        serde_json::json!({
            "reason": "compiler-message",
            "package_id": core,
            "target": { "name": TARGET },
        })
        .to_string(),
        artifact(
            "path+file:///w/iqleb-image#iqleb-image@0.1.0",
            TARGET,
            Some("/t/image"),
        ),
        artifact(core, "integration_media", Some("/t/media")),
        artifact(core, TARGET, Some("/t/core")),
        "Finished".to_string(),
    ]
    .join("\n");
    assert_eq!(executable(&messages).as_deref(), Some("/t/core"));
    assert_eq!(
        executable(&artifact(core, TARGET, None)),
        None,
        "an artifact without an executable"
    );
    assert_eq!(executable(""), None);
}

#[test]
fn the_check_reads_that_binary_with_the_recorded_maximum() {
    assert_eq!(
        check_args("/t/core"),
        [
            "scripts/ci/closure-copies.mjs",
            "--binary",
            "/t/core",
            "--max",
            MAX_FUNCTIONS
        ]
    );
    assert!(MAX_FUNCTIONS.parse::<u32>().is_ok());
    assert!(Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(check_args("")[0])
        .is_file());
}

#[test]
fn the_check_runs_right_after_the_integration_pass_and_before_the_next() {
    let log = RefCell::new(Vec::new());
    let mut checked = Vec::new();
    run_heavy_passes(
        FULL_TEST_ARGS,
        |args| {
            log.borrow_mut().push(format!("build {}", args.join(" ")));
            Ok(())
        },
        |targets| {
            after_pass(targets, &mut checked, None, || {
                log.borrow_mut().push("check".to_string());
                Ok(())
            })
        },
    )
    .unwrap();
    let expected: Vec<String> = [
        format!(
            "build {}",
            heavy_test_pass_args(HEAVY_TEST_PASSES[0]).join(" ")
        ),
        "check".to_string(),
        format!(
            "build {}",
            heavy_test_pass_args(HEAVY_TEST_PASSES[1]).join(" ")
        ),
    ]
    .into_iter()
    .chain(
        HEAVY_TEST_PASSES[2..]
            .iter()
            .map(|targets| format!("build {}", heavy_test_pass_args(targets).join(" "))),
    )
    .collect();
    assert_eq!(log.into_inner(), expected);
    assert_eq!(outcomes(&checked), [(STEP.to_string(), "pass".to_string())]);
}

#[test]
fn a_failed_integration_pass_stops_before_the_check() {
    let mut checked = Vec::new();
    let error = run_heavy_passes(
        FULL_TEST_ARGS,
        |_| Err("no build".to_string()),
        |targets| after_pass(targets, &mut checked, None, || Ok(())),
    )
    .unwrap_err();
    assert_eq!(error, "no build");
    assert!(checked.is_empty());
}

#[test]
fn a_failed_or_skipped_check_is_that_outcome_of_the_step() {
    let mut checked = Vec::new();
    after_pass(&[TARGET], &mut checked, None, || Err("over".to_string()));
    let mut skipped = Vec::new();
    after_pass(&[TARGET], &mut skipped, Some("held".to_string()), || {
        panic!("a skipped check must not run")
    });
    assert_eq!(outcomes(&checked), [(STEP.to_string(), "fail".to_string())]);
    assert_eq!(
        outcomes(&skipped),
        [(STEP.to_string(), "skip: held".to_string())]
    );
}

#[test]
fn only_the_pass_that_builds_the_integration_target_is_checked() {
    let mut checked = Vec::new();
    for targets in &HEAVY_TEST_PASSES[1..] {
        after_pass(targets, &mut checked, None, || {
            panic!("checked {targets:?}")
        });
    }
    assert!(checked.is_empty());
    after_pass(&["integration_text", TARGET], &mut checked, None, || Ok(()));
    assert_eq!(outcomes(&checked), [(STEP.to_string(), "pass".to_string())]);
}

#[test]
fn a_test_command_without_heavy_passes_records_the_step_as_not_built() {
    let mut checked = Vec::new();
    run_heavy_passes(
        XTASK_TEST_ARGS,
        |args| panic!("built {args:?}"),
        |targets| after_pass(targets, &mut checked, None, || Ok(())),
    )
    .unwrap();
    let mut results = Vec::new();
    record(&mut results, checked, None);
    assert_eq!(
        outcomes(&results),
        [(STEP.to_string(), format!("skip: {NOT_BUILT}"))]
    );
}

#[test]
fn the_record_keeps_a_skip_reason_and_a_checked_result() {
    let mut skipped = Vec::new();
    record(
        &mut skipped,
        Vec::new(),
        Some("--skip closure-copies".to_string()),
    );
    assert_eq!(
        outcomes(&skipped),
        [(STEP.to_string(), "skip: --skip closure-copies".to_string())]
    );
    let mut checked = Vec::new();
    after_pass(&[TARGET], &mut checked, None, || Ok(()));
    let mut results = Vec::new();
    record(&mut results, checked, Some("unused".to_string()));
    assert_eq!(outcomes(&results), [(STEP.to_string(), "pass".to_string())]);
}

#[test]
fn the_step_locates_the_binary_before_it_checks() {
    let empty = tempfile::tempdir().unwrap();
    let error = run(empty.path()).unwrap_err();
    assert!(
        error.starts_with(&format!("`cargo {}` exited", locate_args().join(" "))),
        "{error}"
    );
}

#[test]
fn the_test_step_builds_every_heavy_pass_and_calls_after_pass_after_each() {
    let empty = tempfile::tempdir().unwrap();
    let log = RefCell::new(Vec::new());
    let mut output = Vec::new();
    let _ = run_cargo_test_to(
        empty.path(),
        FULL_TEST_ARGS,
        None,
        |args| {
            log.borrow_mut().push(format!("build {}", args.join(" ")));
            Ok(())
        },
        |targets| {
            log.borrow_mut()
                .push(format!("after {}", targets.join(" ")))
        },
        || Ok(None),
        &mut output,
    );
    let expected: Vec<String> = HEAVY_TEST_PASSES
        .iter()
        .flat_map(|targets| {
            [
                format!("build {}", heavy_test_pass_args(targets).join(" ")),
                format!("after {}", targets.join(" ")),
            ]
        })
        .collect();
    assert_eq!(log.into_inner(), expected);
    assert!(String::from_utf8_lossy(&output).contains("could not find `Cargo.toml`"));
}

#[test]
fn around_the_test_step_the_check_is_recorded_after_the_test_result() {
    let mut results = Vec::new();
    around_test(
        &mut results,
        None,
        |results, after_pass| {
            after_pass(&[TARGET]);
            run_step(results, "test", None, || Ok(()));
        },
        || Err("over".to_string()),
    );
    assert_eq!(
        outcomes(&results),
        [
            ("test".to_string(), "pass".to_string()),
            (STEP.to_string(), "fail".to_string())
        ]
    );
}

#[test]
fn around_the_test_step_a_skipped_check_keeps_its_reason_after_the_build() {
    let mut results = Vec::new();
    around_test(
        &mut results,
        Some("held".to_string()),
        |_, after_pass| after_pass(&[TARGET]),
        || panic!("a skipped check must not run"),
    );
    assert_eq!(
        outcomes(&results),
        [(STEP.to_string(), "skip: held".to_string())]
    );
}

#[test]
fn around_a_test_step_that_built_nothing_the_check_is_recorded_as_not_built() {
    let mut results = Vec::new();
    around_test(
        &mut results,
        None,
        |results, _| run_step(results, "test", None, || Ok(())),
        || panic!("checked without a build"),
    );
    assert_eq!(
        outcomes(&results),
        [
            ("test".to_string(), "pass".to_string()),
            (STEP.to_string(), format!("skip: {NOT_BUILT}"))
        ]
    );
}
