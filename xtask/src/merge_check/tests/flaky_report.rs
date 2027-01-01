use super::*;

#[test]
fn a_flaky_report_names_the_ids_and_keeps_each_failure_message_of_the_first_run() {
    let first = "\
running 3 tests
test m::a ... FAILED
test m::b ... FAILED
test m::c ... ok

failures:

---- m::a stdout ----
thread 'm::a' panicked at core/src/m.rs:4:9:
No such file or directory

---- m::b stdout ----
assertion failed: ready

failures:
    m::a
    m::b

test result: FAILED. 1 passed; 2 failed
";
    assert_eq!(
        flaky_report(&["m::a", "m::b"], first),
        "\
flaky: passed on the second run: m::a, m::b
flaky: first run failure output:
---- m::a stdout ----
thread 'm::a' panicked at core/src/m.rs:4:9:
No such file or directory

---- m::b stdout ----
assertion failed: ready

"
    );
}

#[test]
fn a_flaky_report_keeps_the_failure_sections_of_every_test_binary() {
    let first = "\
failures:

---- x stdout ----
boom

failures:
    x

failures:

---- y stdout ----
bang

failures:
    y
";
    assert_eq!(
        flaky_report(&["x", "y"], first),
        "\
flaky: passed on the second run: x, y
flaky: first run failure output:
---- x stdout ----
boom

---- y stdout ----
bang

"
    );
}

#[test]
fn a_test_that_passes_on_the_second_run_logs_the_first_runs_failure() {
    let (outcome, log) = retried_with(
        "test m::a ... FAILED\nfailures:\n\n---- m::a stdout ----\nNotFound\n\nfailures:\n    m::a\n",
        "test m::a ... ok\ntest result: ok. 1 passed; 0 failed\n",
    );
    assert!(outcome.ok);
    assert_eq!(
        log,
        "flaky: passed on the second run: m::a\nflaky: first run failure output:\n---- m::a stdout ----\nNotFound\n\n"
    );
}

fn retried_step() -> Step {
    Step {
        name: "tests",
        args: owned(&["test", "--", "m::"]),
        retry: true,
    }
}

fn assert_not_retried(output: &str) {
    let calls = std::cell::Cell::new(0);
    let run = |_: &[String]| {
        calls.set(calls.get() + 1);
        Outcome {
            ok: calls.get() == 2,
            output: output.to_string(),
        }
    };
    assert!(!with_retry_to(&retried_step(), &run, &mut Vec::new()).ok);
    assert_eq!(calls.get(), 1);
}

#[test]
fn a_should_panic_failure_is_retried_under_its_bare_name() {
    let calls = std::cell::RefCell::new(Vec::new());
    let run = |args: &[String]| {
        calls.borrow_mut().push(args.to_vec());
        Outcome {
            ok: calls.borrow().len() == 2,
            output: if calls.borrow().len() == 1 {
                "test m::sp - should panic ... FAILED\ntest result: FAILED. 0 passed; 1 failed\nerror: test failed, to rerun pass `--lib`\n"
            } else {
                "test m::sp - should panic ... ok\ntest result: ok. 1 passed; 0 failed\n"
            }
            .to_string(),
        }
    };
    assert!(with_retry_to(&retried_step(), &run, &mut Vec::new()).ok);
    assert_eq!(
        calls.borrow()[1],
        owned(&["test", "--", "m::sp", "--exact"])
    );
}

#[test]
fn a_crashed_test_binary_beside_a_named_failure_is_not_retried() {
    assert_not_retried("test m::a ... FAILED\ntest result: FAILED. 0 passed; 1 failed\nerror: test failed, to rerun pass `--lib`\nrunning 4 tests\nerror: test failed, to rerun pass `--test integration`\n\nCaused by:\n  process didn't exit successfully (signal: 11, SIGSEGV: invalid memory reference)\n");
}

#[test]
fn more_failed_results_than_named_failures_are_not_retried() {
    assert_not_retried("test m::a ... FAILED\ntest result: FAILED. 0 passed; 2 failed\nerror: test failed, to rerun pass `--lib`\n");
}

#[test]
fn a_cargo_run_killed_by_a_signal_after_a_named_failure_is_not_retried() {
    assert_not_retried(&format!("test m::a ... FAILED\ntest result: FAILED. 2 passed; 1 failed\nerror: test failed, to rerun pass `--lib`\nrunning 40 tests\ntest t::one ... ok\n{CARGO_EXIT}none (killed by a signal)\n"));
}

#[test]
fn a_retry_that_runs_no_test_keeps_the_first_failure() {
    let first = "test src/lib.rs - (line 3) - compile ... FAILED\ntest result: FAILED. 0 passed; 1 failed\nerror: doctest failed, to rerun pass `-p iqleb-core --doc`\n";
    let calls = std::cell::Cell::new(0);
    let run = |_: &[String]| {
        calls.set(calls.get() + 1);
        if calls.get() == 1 {
            Outcome {
                ok: false,
                output: first.to_string(),
            }
        } else {
            Outcome {
                ok: true,
                output: "running 0 tests\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out\n".to_string(),
            }
        }
    };
    let mut log = Vec::new();
    let outcome = with_retry_to(&retried_step(), &run, &mut log);
    assert!(!outcome.ok);
    assert_eq!(outcome.output, first);
    assert_eq!(calls.get(), 2);
    assert!(log.is_empty());
}

#[test]
fn a_cargo_exit_other_than_a_test_failure_after_a_named_failure_is_not_retried() {
    assert_not_retried(&format!("test m::a ... FAILED\ntest result: FAILED. 2 passed; 1 failed\nerror: test failed, to rerun pass `--lib`\nrunning 40 tests\n{CARGO_EXIT}1\n"));
}

fn retried_with(first: &str, second: &str) -> (Outcome, String) {
    let calls = std::cell::Cell::new(0);
    let run = |_: &[String]| {
        calls.set(calls.get() + 1);
        Outcome {
            ok: calls.get() == 2,
            output: if calls.get() == 1 { first } else { second }.to_string(),
        }
    };
    let mut log = Vec::new();
    let outcome = with_retry_to(&retried_step(), &run, &mut log);
    (outcome, String::from_utf8(log).unwrap())
}

#[test]
fn a_retry_where_a_shared_id_passes_twice_does_not_cover_a_doc_test_that_ran_nowhere() {
    let first = "\
test empty_inputs::a_zero_byte_markdown_file_still_converts ... FAILED
test result: FAILED. 30 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out
error: test failed, to rerun pass `-p iqleb-core --test integration`
test src/lib.rs - (line 31) - compile ... FAILED
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out
error: doctest failed, to rerun pass `-p iqleb-core --doc`
cargo exit code: 101
";
    let second = "\
test empty_inputs::a_zero_byte_markdown_file_still_converts ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 30 filtered out
test empty_inputs::a_zero_byte_markdown_file_still_converts ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 40 filtered out
running 0 tests
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out
";
    let (outcome, log) = retried_with(first, second);
    assert!(!outcome.ok);
    assert_eq!(outcome.output, first);
    assert!(log.is_empty());
}

const ONE_NAMED_FAILURE: &str = "test m::a ... FAILED\ntest result: FAILED. 0 passed; 1 failed\nerror: test failed, to rerun pass `--lib`\n";

#[test]
fn a_doc_test_id_with_spaces_that_passes_on_the_retry_is_flaky() {
    let first = "test src/lib.rs - (line 31) - compile ... FAILED\ntest result: FAILED. 0 passed; 1 failed\nerror: doctest failed, to rerun pass `-p iqleb-core --doc`\n";
    let (outcome, log) = retried_with(
        first,
        "test src/lib.rs - (line 31) - compile ... ok\ntest result: ok. 1 passed; 0 failed\n",
    );
    assert!(outcome.ok);
    assert!(log.starts_with("flaky: passed on the second run: src/lib.rs - (line 31) - compile\n"));
}

#[test]
fn an_id_the_retry_only_ignores_keeps_the_first_failure() {
    let (outcome, log) = retried_with(
        ONE_NAMED_FAILURE,
        "test m::a ... ignored\ntest result: ok. 0 passed; 0 failed; 1 ignored\ntest m::z ... ok\ntest result: ok. 1 passed; 0 failed\n",
    );
    assert_eq!(outcome.output, ONE_NAMED_FAILURE);
    assert!(log.is_empty());
}

#[test]
fn an_id_that_passes_in_one_binary_and_fails_in_another_keeps_the_first_failure() {
    let (outcome, log) = retried_with(
        ONE_NAMED_FAILURE,
        "test m::a ... ok\ntest result: ok. 1 passed; 0 failed\ntest m::a ... FAILED\ntest result: ok. 0 passed; 0 failed\n",
    );
    assert_eq!(outcome.output, ONE_NAMED_FAILURE);
    assert!(log.is_empty());
}

#[test]
fn an_ok_line_of_a_longer_id_does_not_cover_a_shorter_one() {
    let (outcome, log) = retried_with(
        ONE_NAMED_FAILURE,
        "test m::a2 ... ok\ntest m::a::b ... ok\ntest x::m::a ... ok\ntest result: ok. 3 passed; 0 failed\n",
    );
    assert_eq!(outcome.output, ONE_NAMED_FAILURE);
    assert!(log.is_empty());
}

#[test]
fn a_doctest_rerun_line_without_a_failed_result_is_not_retried() {
    assert_not_retried(&format!(
        "{ONE_NAMED_FAILURE}error: doctest failed, to rerun pass `-p iqleb-core --doc`\n"
    ));
}

const ABORTED_AFTER_RESULTS: &str = "\
test registers ... ok
test flaky ... FAILED
test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
error: test failed, to rerun pass `--test late`

Caused by:
  process didn't exit successfully: `/w/target/debug/deps/late-1d5ba265336c1766` (signal: 6, SIGABRT: process abort signal)
error: 1 target failed:
    `--test late`
cargo exit code: 101
";

#[test]
fn a_binary_that_aborts_after_its_failed_result_is_not_retried() {
    let (outcome, log) = retried_with(
        ABORTED_AFTER_RESULTS,
        "test flaky ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out\n",
    );
    assert!(!outcome.ok);
    assert_eq!(outcome.output, ABORTED_AFTER_RESULTS);
    assert!(log.is_empty());
}

#[test]
fn a_truly_flaky_test_in_a_binary_that_exits_normally_still_passes_on_the_retry() {
    let (outcome, log) = retried_with(
        "test registers ... ok\ntest flaky ... FAILED\ntest result: FAILED. 1 passed; 1 failed\nerror: test failed, to rerun pass `--test late`\nerror: 1 target failed:\n    `--test late`\ncargo exit code: 101\n",
        "test flaky ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out\n",
    );
    assert!(outcome.ok);
    assert!(log.starts_with("flaky: passed on the second run: flaky\n"));
}
