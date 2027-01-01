use super::support::*;
use super::*;

#[test]
fn windows_drive_paths_keep_their_file_name_in_the_key() {
    let output = "warning: w\n --> C:\\w\\a.rs:3:5\nwarning: w\n --> C:\\w\\b.rs:3:5\n";

    assert_eq!(
        failure_keys(output),
        ["warning: w @ C:\\w\\a.rs", "warning: w @ C:\\w\\b.rs"]
    );
}

#[test]
fn failure_keys_ignore_cargo_summary_lines_and_read_both_rustfmt_diff_forms() {
    let output = "warning: `x` (bin \"x\") generated 2 warnings\n\
        error: could not compile `x` due to 1 previous error\n\
        warning: build failed, waiting for other jobs to finish...\n\
        error: aborting due to 1 previous error\n\
        Diff in /w/src/a.rs:12:\n\
        Diff in /w/src/b.rs at line 7:\n\
        error: useless use of `format!`\n  --> core/x.rs:3:9\n\
        \u{20}  error: quoted note\n  --> ignored.rs:1:1\n";

    assert_eq!(
        failure_keys(output),
        [
            "fmt @ /w/src/a.rs",
            "fmt @ /w/src/b.rs",
            "error: useless use of `format!` @ core/x.rs"
        ]
    );
}

#[test]
fn span_without_a_column_keeps_the_whole_location() {
    let output = "warning: w\n --> C:\\w\\a.rs:3\n";

    assert_eq!(failure_keys(output), ["warning: w @ C:\\w\\a.rs:3"]);
}

#[test]
fn spanless_error_is_kept_when_a_new_diagnostic_header_follows() {
    let output = format!(
        "error: failed to run custom build command for `bench v0.1.0`\n{}",
        diag("useless format", "a.rs", 3)
    );

    assert_eq!(
        failure_keys(&output),
        [
            "error: failed to run custom build command for `bench v0.1.0`",
            "warning: useless format @ a.rs"
        ]
    );
}

#[test]
fn spanless_error_is_kept_when_a_rustfmt_diff_follows() {
    let output = "error: linker `cc` not found\nDiff in /w/src/a.rs:12:\n";

    assert_eq!(
        failure_keys(output),
        ["error: linker `cc` not found", "fmt @ /w/src/a.rs"]
    );
}

#[test]
fn failed_test_lines_become_keys_and_summary_lines_do_not() {
    let output = "test a::b ... ok\ntest a::c ... FAILED\ntest result: FAILED. 1 passed; 1 failed\n    test d::e ... FAILED\n";

    assert_eq!(failed_test_ids(output), ["a::c"]);
    assert_eq!(failure_keys(output), ["test a::c", "test d::e"]);
}

#[test]
fn a_spanless_error_before_a_failed_test_keeps_both_keys() {
    let output = "error: something broke\ntest a::c ... FAILED\n";

    assert_eq!(
        failure_keys(output),
        ["error: something broke", "test a::c"]
    );
}

#[test]
fn passed_and_failed_sums_every_result_line() {
    let output = "test result: ok. 5 passed; 0 failed; 1 ignored; 0 measured; 2 filtered out\ntest result: FAILED. 3 passed; 2 failed; 0 ignored\nrunning 9 tests\n";

    assert_eq!(passed_and_failed(output), 10);
    assert_eq!(passed_and_failed("no results"), 0);
}

#[test]
fn cargo_test_summary_errors_are_not_keys() {
    let output = "test a::c ... FAILED\nerror: test failed, to rerun pass `-p iqleb-cli --test integration`\nerror: 1 target failed:\n    `-p iqleb-cli --test integration`\n";

    assert_eq!(failure_keys(output), ["test a::c"]);
}

#[test]
fn a_failed_should_panic_test_is_named_without_its_ending() {
    let output = "test tests::sp - should panic ... FAILED\n";

    assert_eq!(failed_test_ids(output), ["tests::sp"]);
    assert_eq!(failure_keys(output), ["test tests::sp"]);
}
