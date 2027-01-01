use std::ffi::OsStr;

use super::*;

#[test]
fn cargo_commands_carry_the_memory_derived_job_limit() {
    record_build_jobs(Some(5));
    let jobs = BUILD_JOBS.get().expect("recorded").to_string();

    for args in [&["test", "--workspace"][..], &["clippy", "--workspace"][..]] {
        let command = cargo_command(Path::new("worktree"), Path::new("target"), &owned(args));
        let set = command
            .get_envs()
            .find(|(key, _)| *key == OsStr::new("CARGO_BUILD_JOBS"))
            .and_then(|(_, value)| value);
        assert_eq!(set, Some(OsStr::new(&jobs)), "{args:?}");
    }
}

fn pass_targets(passes: &[Vec<String>]) -> Vec<Vec<&str>> {
    passes
        .iter()
        .map(|pass| {
            assert_eq!(pass[..FULL_TEST_ARGS.len()], owned(FULL_TEST_ARGS)[..]);
            assert!(pass.contains(&"--no-run".to_string()));
            pass.windows(2)
                .filter(|pair| pair[0] == "--test")
                .map(|pair| pair[1].as_str())
                .collect()
        })
        .collect()
}

#[test]
fn a_whole_workspace_test_step_prebuilds_the_heavy_binaries_like_the_preflight() {
    let passes = prebuild_passes(&owned(FULL_TEST_ARGS));

    assert_eq!(
        pass_targets(&passes),
        vec![
            vec!["integration", "integration_text", "integration_archives"],
            vec![
                "integration_documents",
                "integration_spreadsheets",
                "integration_markup",
                "integration_columnar"
            ]
        ]
    );
}

#[test]
fn a_selected_test_step_prebuilds_only_the_heavy_binaries_it_selects() {
    let mut args = owned(FULL_TEST_ARGS);
    args.extend(owned(&[
        "--test",
        "integration_documents",
        "--test",
        "small",
        "--",
        "m::",
    ]));

    assert_eq!(
        pass_targets(&prebuild_passes(&args)),
        vec![vec!["integration_documents"]]
    );

    let mut small = owned(FULL_TEST_ARGS);
    small.extend(owned(&["--test", "small"]));
    assert!(prebuild_passes(&small).is_empty());
    assert!(prebuild_passes(&owned(&["test", "-p", "iqleb-cli", "--locked"])).is_empty());
}

#[test]
fn a_failed_prebuild_fails_the_step_without_running_the_tests() {
    let step = Step {
        name: "test",
        args: owned(FULL_TEST_ARGS),
        retry: false,
    };
    let ran = std::cell::RefCell::new(Vec::new());
    let run = |args: &[String]| {
        ran.borrow_mut().push(args.to_vec());
        Outcome {
            ok: false,
            output: "prebuild failed".to_string(),
        }
    };

    let outcome = prebuild_then_test(&step, &run);

    assert!(!outcome.ok);
    assert_eq!(outcome.output, "prebuild failed");
    let ran = ran.into_inner();
    assert_eq!(ran.len(), 1);
    assert!(ran[0].contains(&"--no-run".to_string()));
}

#[test]
fn a_successful_prebuild_runs_the_tests_and_keeps_their_verdict() {
    let step = Step {
        name: "test",
        args: owned(FULL_TEST_ARGS),
        retry: false,
    };
    let ran = std::cell::RefCell::new(Vec::new());
    let run = |args: &[String]| {
        ran.borrow_mut().push(args.to_vec());
        Outcome {
            ok: args.contains(&"--no-run".to_string()),
            output: String::new(),
        }
    };

    let outcome = prebuild_then_test(&step, &run);

    assert!(!outcome.ok);
    assert_eq!(ran.into_inner().last(), Some(&step.args));
}
