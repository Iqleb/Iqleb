use super::*;

#[test]
fn parse_args_defaults_to_head_against_main() {
    let none: Vec<String> = Vec::new();
    let named = ["pr-branch", "--base", "dev"].map(String::from);

    assert_eq!(
        parse_args(&none).unwrap(),
        ("HEAD".to_string(), "main".to_string(), false, None)
    );
    assert_eq!(
        parse_args(&named).unwrap(),
        ("pr-branch".to_string(), "dev".to_string(), false, None)
    );
    assert!(parse_args(&["--tests".to_string()]).unwrap().2);
    assert!(parse_args(&["--bogus".to_string()]).is_err());
    assert!(parse_args(&["a".to_string(), "b".to_string()]).is_err());
    assert!(parse_args(&["--base".to_string()]).is_err());
}

#[test]
fn the_fmt_step_formats_one_package_per_call_and_fails_when_any_package_fails() {
    let calls = std::cell::RefCell::new(Vec::new());
    let outcome = fmt_packages(&|args| {
        calls.borrow_mut().push(args.to_vec());
        Outcome {
            ok: args[2] != "xtask",
            output: format!("{} ", args[2]),
        }
    });

    let calls = calls.into_inner();
    let packages: Vec<&str> = calls.iter().map(|args| args[2].as_str()).collect();
    assert_eq!(packages, FMT_PACKAGES);
    for args in &calls {
        assert_eq!(args[..2], ["fmt", "-p"]);
        assert_eq!(args[3..], ["--", "--check"]);
    }
    assert!(!outcome.ok);
    assert!(
        outcome.output.contains("iqleb-shell-ext xtask iqleb-bench"),
        "{}",
        outcome.output
    );
    assert!(
        fmt_packages(&|_| Outcome {
            ok: true,
            output: String::new()
        })
        .ok
    );
}

#[test]
fn lint_class_steps_use_the_full_profile_definitions() {
    let steps = steps();
    let args = |name: &str| steps.iter().find(|s| s.name == name).unwrap().args.clone();

    assert_eq!(args("clippy"), keep_going(FULL_CLIPPY_ARGS));
    assert_eq!(args("clippy-features"), keep_going(FEATURE_CLIPPY_ARGS));
    assert_eq!(
        args("ipc-contract")[..GENERATOR_ARGS.len() + 1],
        *keep_going(GENERATOR_ARGS)
    );
    assert_eq!(args("frontend-formats"), owned(FRONTEND_FORMATS_CHECK_ARGS));
    assert_eq!(args("agent-skills"), owned(AGENT_SKILLS_CHECK_ARGS));
    for name in ["clippy", "clippy-features", "ipc-contract"] {
        assert_eq!(args(name)[1], "--keep-going", "{name}");
    }
    assert_eq!(
        args("ipc-contract").last().map(String::as_str),
        Some("--check")
    );
    for step in &steps {
        assert!(
            crate::preflight::FULL_STEPS.contains(&step.name)
                || crate::preflight::FAST_STEPS.contains(&step.name),
            "{}",
            step.name
        );
    }
}

#[test]
fn exit_code_is_nonzero_only_when_something_is_introduced() {
    let finding = |verdict| Finding {
        step: "clippy",
        verdict,
        keys: Vec::new(),
        tail: Vec::new(),
        log: None,
    };

    assert_eq!(exit_code(&[]), 0);
    assert_eq!(exit_code(&[finding(Verdict::Inherited)]), 0);
    assert_eq!(
        exit_code(&[finding(Verdict::Inherited), finding(Verdict::Introduced)]),
        EXIT_INTRODUCED
    );
}
