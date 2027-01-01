use super::*;

fn owned(args: &[&str]) -> Vec<String> {
    args.iter().map(|arg| arg.to_string()).collect()
}

#[test]
fn prefix_equals_the_preflight_test_arguments() {
    let built = cargo_args(&owned(&["--no-run"])).unwrap();

    assert_eq!(built[..FULL_TEST_ARGS.len()], owned(FULL_TEST_ARGS)[..]);
    assert_eq!(built[FULL_TEST_ARGS.len()..], owned(&["--no-run"])[..]);
}

#[test]
fn caller_arguments_follow_the_prefix_unchanged() {
    let args = owned(&["--test", "integration", "--", "count_wording::"]);
    let built = cargo_args(&args).unwrap();

    assert_eq!(built[FULL_TEST_ARGS.len()..], args[..]);
}

#[test]
fn refuses_to_run_every_test_binary() {
    for args in [
        owned(&[]),
        owned(&["--test", "integration"]),
        owned(&["--test", "integration", "--"]),
        owned(&["--"]),
    ] {
        assert!(cargo_args(&args).is_err(), "{args:?}");
    }
}

#[test]
fn accepts_a_filter_after_the_separator() {
    assert!(cargo_args(&owned(&["--", "count_wording::"])).is_ok());
}

#[test]
fn a_flag_that_the_prefix_already_holds_is_not_passed_twice() {
    let args = owned(&[
        "--workspace",
        "--no-fail-fast",
        "--locked",
        "--",
        "--locked",
    ]);
    let built = cargo_args(&args).unwrap();

    assert_eq!(
        built[FULL_TEST_ARGS.len()..],
        owned(&["--", "--locked"])[..]
    );
}
