use super::*;

#[test]
fn cancellation_is_shared_by_clones() {
    let first = CancellationToken::new();
    let second = first.clone();
    assert!(!second.is_cancelled());

    first.cancel();

    assert!(second.is_cancelled());
    assert_eq!(
        WorkControl::without_deadline(second)
            .checkpoint()
            .expect_err("cancelled work must stop")
            .code(),
        SafetyCode::Cancelled
    );
}

#[test]
fn an_already_cancelled_operation_never_waits_for_a_clock() {
    let cancellation = CancellationToken::new();
    cancellation.cancel();
    let control = WorkControl::new(cancellation, Some(Instant::now()));

    assert_eq!(
        control
            .checkpoint()
            .expect_err("cancellation takes precedence")
            .code(),
        SafetyCode::Cancelled
    );
}

#[test]
fn an_expired_deadline_is_deterministic_without_sleeping() {
    let expired = Instant::now()
        .checked_sub(Duration::from_secs(1))
        .expect("an instant one second ago exists");
    let control = WorkControl::new(CancellationToken::new(), Some(expired));

    assert_eq!(
        control
            .checkpoint()
            .expect_err("expired work must stop")
            .code(),
        SafetyCode::TimedOut
    );
}

#[test]
fn default_constructor_has_the_document_timeout() {
    let control = WorkControl::default();
    let deadline = control.deadline().expect("default deadline");
    let remaining = deadline.saturating_duration_since(Instant::now());

    assert!(remaining <= DEFAULT_WORK_TIMEOUT);
    assert!(remaining >= DEFAULT_WORK_TIMEOUT.saturating_sub(Duration::from_secs(10)));
}

#[test]
fn an_unrepresentable_timeout_falls_back_to_a_finite_deadline() {
    let control = WorkControl::with_timeout(CancellationToken::new(), Duration::MAX);
    let deadline = control.deadline().expect("finite fallback deadline");
    let remaining = deadline.saturating_duration_since(Instant::now());

    assert!(remaining <= DEFAULT_WORK_TIMEOUT);
}

#[test]
fn debug_builds_allow_an_hour_and_release_keeps_thirty_seconds() {
    assert_eq!(RELEASE_WORK_TIMEOUT, Duration::from_secs(30));
    let expected = if cfg!(debug_assertions) {
        Duration::from_secs(3600)
    } else {
        RELEASE_WORK_TIMEOUT
    };
    assert_eq!(DEFAULT_WORK_TIMEOUT, expected);
}
