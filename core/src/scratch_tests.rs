use crate::scratch::{denied, file, retrying, ATTEMPTS};
use std::io::{Error, ErrorKind, Read, Seek, Write};

fn refused_then_created(refusals: usize, kind: ErrorKind) -> (Result<usize, Error>, usize) {
    let mut calls = 0;
    let outcome = retrying(denied, || {
        calls += 1;
        if calls > refusals {
            Ok(calls)
        } else {
            Err(Error::from(kind))
        }
    });
    (outcome, calls)
}

#[test]
fn a_name_windows_refuses_as_access_denied_is_tried_again() {
    let (outcome, calls) = refused_then_created(2, ErrorKind::PermissionDenied);
    assert_eq!(outcome.expect("a later name is created"), 3);
    assert_eq!(calls, 3);
}

#[test]
fn a_temporary_directory_that_stays_unwritable_is_still_refused() {
    let (outcome, calls) = refused_then_created(usize::MAX, ErrorKind::PermissionDenied);
    assert_eq!(
        outcome.expect_err("refused").kind(),
        ErrorKind::PermissionDenied
    );
    assert_eq!(calls, ATTEMPTS);
    assert!((2..=8).contains(&ATTEMPTS));
}

#[test]
fn any_other_failure_is_reported_at_once() {
    let (outcome, calls) = refused_then_created(usize::MAX, ErrorKind::StorageFull);
    assert_eq!(outcome.expect_err("refused").kind(), ErrorKind::StorageFull);
    assert_eq!(calls, 1);
}

#[test]
fn a_scratch_file_reads_back_what_was_written() {
    let mut scratch = file().expect("scratch file");
    scratch.write_all(b"rows").expect("write");
    scratch.rewind().expect("rewind");
    let mut text = String::new();
    scratch.read_to_string(&mut text).expect("read");
    assert_eq!(text, "rows");
}
