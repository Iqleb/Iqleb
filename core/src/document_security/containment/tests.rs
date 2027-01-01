use std::sync::atomic::{AtomicBool, Ordering};

use super::*;
use crate::document_security::CancellationToken;

#[test]
fn pre_checkpoint_stops_before_the_parser_is_called() {
    let cancellation = CancellationToken::new();
    cancellation.cancel();
    let control = WorkControl::without_deadline(cancellation);
    let called = AtomicBool::new(false);

    let error = contained("parser", &control, || {
        called.store(true, Ordering::Relaxed);
        Ok(())
    })
    .expect_err("cancelled parser must not run");

    assert_eq!(error.code(), SafetyCode::Cancelled);
    assert!(!called.load(Ordering::Relaxed));
}

#[test]
fn a_parser_panic_has_a_stable_safety_code() {
    let control = WorkControl::without_deadline(CancellationToken::new());

    let error = contained("parser", &control, || -> Result<(), SafetyError> {
        panic!("third-party parser detail must not escape")
    })
    .expect_err("panic must be contained");

    assert_eq!(error.code(), SafetyCode::ParserPanic);
    assert_eq!(error.stage(), "parser");
}

#[test]
fn post_checkpoint_observes_cancellation_that_arrives_during_parsing() {
    let cancellation = CancellationToken::new();
    let control = WorkControl::without_deadline(cancellation.clone());

    let error = contained("parser", &control, || {
        cancellation.cancel();
        Ok(())
    })
    .expect_err("post-checkpoint cancellation must win");

    assert_eq!(error.code(), SafetyCode::Cancelled);
}

#[test]
fn parser_safety_errors_remain_classified() {
    let control = WorkControl::without_deadline(CancellationToken::new());
    let expected = SafetyError::new(SafetyCode::Malformed, "parser", "bad input");

    let actual = contained("parser", &control, || Err::<(), _>(expected.clone()))
        .expect_err("parser error must propagate");

    assert_eq!(actual, expected);
}
