use super::argument_parsing::defaults;
use super::*;

#[test]
fn arguments_accept_test_threads_flag_and_equals_form() {
    assert_eq!(
        parse_args(&["--test-threads".to_string(), "2".to_string()]).unwrap(),
        ParseResult::Run(Options {
            test_threads: Some(2),
            ..defaults()
        })
    );

    assert_eq!(
        parse_args(&["--test-threads=4".to_string(), "--merged".to_string()]).unwrap(),
        ParseResult::Run(Options {
            merged: true,
            test_threads: Some(4),
            ..defaults()
        })
    );
}

#[test]
fn arguments_reject_invalid_test_threads_values() {
    assert!(parse_args(&["--test-threads".to_string()]).is_err());
    assert!(parse_args(&["--test-threads".to_string(), "0".to_string()]).is_err());
    assert!(parse_args(&["--test-threads".to_string(), "abc".to_string()]).is_err());
    assert!(parse_args(&["--test-threads".to_string(), "--merged".to_string()]).is_err());
    assert!(parse_args(&["--test-threads=".to_string()]).is_err());
    assert!(parse_args(&[
        "--test-threads".to_string(),
        "2".to_string(),
        "--test-threads".to_string(),
        "4".to_string(),
    ])
    .is_err());
}

#[test]
fn resolve_test_threads_prioritizes_cli_flag_over_env_var() {
    let options = Options {
        test_threads: Some(2),
        ..defaults()
    };
    let resolved = options
        .resolve_test_threads(|_| Ok("4".to_string()))
        .unwrap();
    assert_eq!(resolved, Some(2));
}

#[test]
fn resolve_test_threads_inherits_valid_env_var() {
    let options = defaults();
    let resolved = options
        .resolve_test_threads(|key| {
            if key == "RUST_TEST_THREADS" {
                Ok("3".to_string())
            } else {
                Err(std::env::VarError::NotPresent)
            }
        })
        .unwrap();
    assert_eq!(resolved, Some(3));
}

#[test]
fn resolve_test_threads_rejects_invalid_env_var() {
    let options = defaults();
    assert!(options
        .resolve_test_threads(|_| Ok("0".to_string()))
        .is_err());
    assert!(options
        .resolve_test_threads(|_| Ok("invalid".to_string()))
        .is_err());
}

#[test]
fn cargo_test_args_appends_threads_when_configured() {
    let base = &["test", "--workspace", "--locked"];
    assert_eq!(
        cargo_test_args(base, None),
        vec!["test", "--workspace", "--locked"]
    );
    assert_eq!(
        cargo_test_args(base, Some(2)),
        vec![
            "test",
            "--workspace",
            "--locked",
            "--",
            "--test-threads",
            "2"
        ]
    );
}

#[test]
fn test_step_name_reflects_concurrency() {
    assert_eq!(test_step_name(None), "test");
    assert_eq!(test_step_name(Some(2)), "test (threads: 2)");
}

#[test]
fn resolve_test_threads_caps_libtest_when_nothing_is_set() {
    let options = defaults();
    let resolved = options
        .resolve_test_threads(|_| Err(std::env::VarError::NotPresent))
        .unwrap();
    assert_eq!(resolved, Some(DEFAULT_TEST_THREADS));
}
