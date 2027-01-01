use super::held::{retry_while_held, ATTEMPTS};
use std::io::Error;
use std::time::Duration;

fn published_after(refusals: usize, code: i32) -> (Result<(), Error>, usize) {
    let mut calls = 0;
    let outcome = retry_while_held(Duration::ZERO, || {
        calls += 1;
        if calls > refusals {
            Ok(())
        } else {
            Err(Error::from_raw_os_error(code))
        }
    });
    (outcome, calls)
}

#[test]
fn a_file_that_windows_holds_for_a_moment_is_published() {
    for code in [5, 32] {
        let (outcome, calls) = published_after(3, code);
        assert!(outcome.is_ok(), "{code}");
        assert_eq!(calls, 4, "{code}");
    }
}

#[test]
fn a_file_that_stays_held_is_reported_with_its_own_error() {
    for code in [5, 32] {
        let (outcome, calls) = published_after(usize::MAX, code);
        assert_eq!(outcome.unwrap_err().raw_os_error(), Some(code));
        assert_eq!(calls, ATTEMPTS);
    }
}

#[test]
fn another_failure_is_reported_at_once() {
    let (outcome, calls) = published_after(usize::MAX, 17);
    assert_eq!(outcome.unwrap_err().raw_os_error(), Some(17));
    assert_eq!(calls, 1);
}
