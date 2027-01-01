use super::*;

pub(in crate::preflight) fn defaults() -> Options {
    Options {
        profile: Profile::Full,
        merged: false,
        base: None,
        msrv: false,
        all_steps: false,
        moved_only: None,
        test_threads: None,
        skip: Vec::new(),
        allow_skip: Vec::new(),
        carry_test: false,
        affected: false,
    }
}

#[test]
fn usage_states_the_clean_tree_requirement() {
    assert!(USAGE.contains("uncommitted or untracked files"));
}

#[test]
fn arguments_accept_msrv_alongside_merged_and_skip() {
    assert_eq!(
        parse_args(&[
            "--merged".to_string(),
            "--msrv".to_string(),
            "--skip".to_string(),
            "frontend".to_string(),
        ])
        .unwrap(),
        ParseResult::Run(Options {
            merged: true,
            msrv: true,
            skip: vec!["frontend".to_string()],
            ..defaults()
        })
    );
}

#[test]
fn default_profile_is_backward_compatible_with_explicit_full() {
    assert_eq!(
        parse_args(&[]).unwrap(),
        parse_args(&["--profile=full".to_string()]).unwrap()
    );
    assert_eq!(parse_args(&[]).unwrap(), ParseResult::Run(defaults()));
}

#[test]
fn fast_profile_accepts_only_its_own_skips() {
    assert_eq!(
        parse_args(&[
            "--profile".to_string(),
            "fast".to_string(),
            "--skip".to_string(),
            "agent-parity".to_string(),
        ])
        .unwrap(),
        ParseResult::Run(Options {
            profile: Profile::Fast,
            skip: vec!["agent-parity".to_string()],
            ..defaults()
        })
    );

    let error = parse_args(&[
        "--profile=fast".to_string(),
        "--skip".to_string(),
        "test".to_string(),
    ])
    .unwrap_err();
    assert!(error.contains("step 'test' is not part of the fast profile"));
}

#[test]
fn fast_profile_rejects_full_gate_flags() {
    let merged = parse_args(&["--profile=fast".to_string(), "--merged".to_string()]).unwrap_err();
    assert!(merged.contains("--merged requires the full profile"));

    let msrv = parse_args(&["--profile=fast".to_string(), "--msrv".to_string()]).unwrap_err();
    assert!(msrv.contains("--msrv requires the full profile"));
}

#[test]
fn base_needs_a_commit_and_the_merged_flag() {
    let parse = |args: &[&str]| parse_args(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>());
    let ParseResult::Run(options) = parse(&["--merged", "--base", "abc"]).unwrap() else {
        panic!("expected a run");
    };
    assert_eq!(options.base.as_deref(), Some("abc"));
    for args in [
        vec!["--base", "abc"],
        vec!["--profile=fast", "--base", "abc"],
    ] {
        let error = parse(&args).unwrap_err();
        assert!(error.contains("--base requires --merged"), "{error}");
    }
    let error = parse(&["--merged", "--base"]).unwrap_err();
    assert!(error.contains("--base needs a commit"), "{error}");
}

#[test]
fn usage_preserves_the_quoted_merged_tree_rule() {
    assert!(USAGE.contains("\"on the merged tree\""));
}

#[test]
fn arguments_reject_a_missing_skip_value_and_unknown_flag() {
    assert!(parse_args(&["--skip".to_string()]).is_err());
    assert!(parse_args(&["--skip".to_string(), "--msrv".to_string()]).is_err());
    assert!(parse_args(&["--msrvv".to_string()]).is_err());
    assert!(parse_args(&["--msrvv".to_string(), "--help".to_string()]).is_err());
    assert!(parse_args(&["--profile".to_string()]).is_err());
    assert!(parse_args(&["--profile=turbo".to_string()]).is_err());
    assert!(parse_args(&["--profile=fast".to_string(), "--profile=full".to_string()]).is_err());
}

#[test]
fn allow_skip_accepts_only_the_other_platform_step() {
    let ParseResult::Run(options) =
        parse_args(&["--allow-skip".to_string(), "other-platform".to_string()]).unwrap()
    else {
        panic!("expected a run");
    };
    assert_eq!(options.allow_skip, ["other-platform"]);
    assert!(options.skip.is_empty());
    for args in [
        vec!["--allow-skip", "fmt"],
        vec!["--allow-skip"],
        vec!["--profile=fast", "--allow-skip", "other-platform"],
    ] {
        let args: Vec<String> = args.into_iter().map(String::from).collect();
        assert!(parse_args(&args).is_err(), "{args:?}");
    }
}

#[test]
fn affected_belongs_to_the_full_profile() {
    let affected = "--affected".to_string();
    let expected = Options {
        affected: true,
        ..defaults()
    };
    assert_eq!(
        parse_args(std::slice::from_ref(&affected)).unwrap(),
        ParseResult::Run(expected)
    );
    let error = parse_args(&["--profile=fast".to_string(), affected]).unwrap_err();
    assert!(error.starts_with("--affected requires the full profile"));
}
