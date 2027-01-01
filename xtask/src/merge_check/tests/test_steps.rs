use super::support::*;
use super::*;

#[test]
fn test_steps_use_the_preflight_test_arguments_and_never_name_a_package() {
    let selection = select(
        &paths(&[
            "core/tests/decimalss.rs",
            "core/tests/claim_sweep.rs",
            "cli/src/batch/tests.rs",
        ]),
        &paths(&["claim_sweep"]),
        &[],
        &[],
    );
    let steps = test_steps(&selection);

    assert_eq!(steps.len(), 2);
    for step in &steps {
        assert!(step.retry, "{}", step.name);
        assert_eq!(step.args[..FULL_TEST_ARGS.len()], owned(FULL_TEST_ARGS)[..]);
        assert!(!step.args.iter().any(|arg| arg == "-p"), "{}", step.name);
    }
    assert_eq!(steps[0].name, "tests");
    assert_eq!(
        steps[0].args[FULL_TEST_ARGS.len()..],
        owned(&[
            "--test",
            "integration",
            "--test",
            "integration_archives",
            "--test",
            "integration_columnar",
            "--test",
            "integration_documents",
            "--test",
            "integration_markup",
            "--test",
            "integration_media",
            "--test",
            "integration_spreadsheets",
            "--test",
            "integration_text",
            "--test",
            "integration_xtask",
            "--lib",
            "--bins",
            "--",
            "decimalss::",
            "batch::tests::"
        ])[..]
    );
    assert_eq!(steps[1].name, "tests-targets");
    assert_eq!(
        steps[1].args[FULL_TEST_ARGS.len()..],
        owned(&["--test", "claim_sweep"])[..]
    );
    assert!(test_steps(&Selection::default()).is_empty());
}

#[test]
fn a_selection_without_unit_tests_leaves_out_lib_and_bins() {
    let selection = select(&paths(&["cli/tests/all_sheets.rs"]), &[], &[], &[]);
    let steps = test_steps(&selection);

    assert!(!steps[0]
        .args
        .iter()
        .any(|arg| arg == "--lib" || arg == "--bins"));
}

#[test]
fn retry_args_replace_the_filters_with_the_failed_ids_and_ask_for_exact_matches() {
    let with_filters = owned(&["test", "--test", "integration", "--", "x::", "y::"]);
    let without = owned(&["test", "--test", "claim_sweep"]);

    assert_eq!(
        retry_args(&with_filters, &["x::a", "y::b"]),
        owned(&[
            "test",
            "--test",
            "integration",
            "--",
            "x::a",
            "y::b",
            "--exact"
        ])
    );
    assert_eq!(
        retry_args(&without, &["t"]),
        owned(&["test", "--test", "claim_sweep", "--", "t", "--exact"])
    );
}

#[test]
fn a_test_build_is_recognised_by_a_test_binary_that_only_core_builds() {
    let target = tempfile::tempdir().unwrap();
    assert!(!has_test_build(target.path()));
    let deps = target.path().join("debug").join("deps");
    std::fs::create_dir_all(&deps).unwrap();
    for name in [
        "integration-0123abcd",
        "integration_documents-0123abcd.d",
        "integration_documents-0123abcd.rmeta",
        "libintegration_documents-1.rlib",
        "integration_documents-",
    ] {
        std::fs::write(deps.join(name), "").unwrap();
    }
    assert!(!has_test_build(target.path()));
    std::fs::write(deps.join("integration_documents-0123abcd"), "").unwrap();
    assert!(has_test_build(target.path()));
}

fn outcome(ok: bool, output: &str) -> Outcome {
    Outcome {
        ok,
        output: output.to_string(),
    }
}

fn test_step_with(args: &[&str], retry: bool) -> Step {
    Step {
        name: "tests",
        args: owned(args),
        retry,
    }
}

#[test]
fn a_failing_test_step_is_run_again_for_the_failed_ids_only_and_the_second_run_decides() {
    let calls = std::cell::RefCell::new(Vec::new());
    let step = test_step_with(&["test", "--", "m::"], true);
    let flaky = |args: &[String]| {
        calls.borrow_mut().push(args.to_vec());
        if calls.borrow().len() == 1 {
            outcome(false, "test m::a ... FAILED\ntest m::b ... FAILED\n")
        } else {
            outcome(
                true,
                "test m::a ... ok\ntest m::b ... ok\ntest result: ok. 2 passed; 0 failed\n",
            )
        }
    };

    assert!(with_retry(&step, &flaky).ok);
    assert_eq!(calls.borrow().len(), 2);
    assert_eq!(
        calls.borrow()[1],
        owned(&["test", "--", "m::a", "m::b", "--exact"])
    );

    let calls = std::cell::RefCell::new(0);
    let real = |_: &[String]| {
        *calls.borrow_mut() += 1;
        outcome(false, "test m::a ... FAILED\n")
    };
    let second = with_retry(&step, &real);
    assert!(!second.ok);
    assert_eq!(*calls.borrow(), 2);
}

#[test]
fn a_passing_step_a_lint_step_and_a_failure_without_test_ids_are_not_run_again() {
    let count = std::cell::RefCell::new(0);
    let run = |ok: bool, output: &'static str| move |_: &[String]| outcome(ok, output);
    let counting = |ok: bool, output: &'static str| {
        let count = &count;
        move |_: &[String]| {
            *count.borrow_mut() += 1;
            outcome(ok, output)
        }
    };

    assert!(with_retry(&test_step_with(&[], true), &run(true, "")).ok);
    assert!(
        !with_retry(
            &test_step_with(&[], false),
            &counting(false, "test a ... FAILED\n")
        )
        .ok
    );
    assert_eq!(*count.borrow(), 1);
    assert!(
        !with_retry(
            &test_step_with(&[], true),
            &counting(false, "error: boom\n")
        )
        .ok
    );
    assert_eq!(*count.borrow(), 2);
}

#[test]
fn test_steps_print_one_verdict_line_per_id_and_lint_steps_keep_the_header_form() {
    let steps = vec![
        step("clippy", Vec::new()),
        test_step_with(&[], true),
        Step {
            name: "tests-targets",
            args: Vec::new(),
            retry: true,
        },
    ];
    let found = vec![
        Finding {
            step: "clippy",
            verdict: Verdict::Inherited,
            keys: vec!["warning: x @ a.rs".to_string()],
            tail: Vec::new(),
            log: None,
        },
        Finding {
            step: "tests",
            verdict: Verdict::Introduced,
            keys: vec!["test m::a".to_string(), "test m::b".to_string()],
            tail: Vec::new(),
            log: None,
        },
    ];

    assert_eq!(
        finding_lines(&steps, &found),
        [
            "inherited clippy",
            "  warning: x @ a.rs",
            "introduced: m::a",
            "introduced: m::b",
            "ok tests-targets"
        ]
    );
}

#[test]
fn a_windows_test_binary_with_an_exe_suffix_counts_as_a_test_build() {
    let target = tempfile::tempdir().unwrap();
    let deps = target.path().join("debug").join("deps");
    std::fs::create_dir_all(&deps).unwrap();
    std::fs::write(deps.join("integration_documents-0123abcd.exe"), "").unwrap();

    assert!(has_test_build(target.path()));
}

#[test]
fn a_test_build_in_cargo_build_dir_layout_v2_counts_as_a_test_build() {
    let target = tempfile::tempdir().unwrap();
    let out = target
        .path()
        .join("debug")
        .join("build")
        .join("iqleb-core")
        .join("0123456789abcdef")
        .join("out");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("integration_documents-0123abcd.exe"), "").unwrap();

    assert!(has_test_build(target.path()));
}

#[test]
fn every_core_integration_binary_is_run_for_module_filters() {
    let manifest =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/Cargo.toml"))
            .unwrap();
    let declared: Vec<String> = test_targets(&manifest)
        .into_iter()
        .filter(|name| name.starts_with("integration"))
        .collect();

    assert_eq!(declared, INTEGRATION_TARGETS);
}

#[test]
fn module_filters_reach_the_test_program_of_every_crate() {
    let selection = Selection {
        modules: ["pr_evidence::".to_string()].into(),
        ..Selection::default()
    };
    let steps = test_steps(&selection);
    for krate in ["core", "cli", "core-formats", "iqleb-image", "xtask"] {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join(krate)
            .join("Cargo.toml");
        let declared = test_targets(&std::fs::read_to_string(manifest).unwrap());
        for name in declared
            .iter()
            .filter(|name| name.starts_with("integration"))
        {
            assert!(steps[0].args.contains(name), "{krate} {name}");
        }
    }
}

#[test]
fn the_target_that_builds_the_program_is_selected_by_its_own_name() {
    let changed = ["cli/tests/program_starts.rs".to_string()];
    let selection = select(&changed, &[], &[], &[]);
    assert_eq!(selection.targets, ["program_starts".to_string()].into());
    assert!(selection.modules.is_empty());
}

#[test]
fn a_test_step_failing_without_a_test_id_still_prints_its_verdict() {
    let steps = vec![test_step_with(&[], true)];
    let found = vec![Finding {
        step: "tests",
        verdict: Verdict::Introduced,
        keys: Vec::new(),
        tail: Vec::new(),
        log: None,
    }];

    assert_eq!(finding_lines(&steps, &found), ["introduced tests"]);
}
