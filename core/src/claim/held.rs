use std::io::{Error, Result};
use std::time::Duration;

pub(super) const ATTEMPTS: usize = 9;
const PAUSE: Duration = Duration::from_millis(25);
const ACCESS_DENIED: i32 = 5;
const SHARING_VIOLATION: i32 = 32;

pub(super) fn once_released<T>(mut publish: impl FnMut() -> Result<T>) -> Result<T> {
    if cfg!(windows) {
        retry_while_held(PAUSE, publish)
    } else {
        publish()
    }
}

pub(super) fn retry_while_held<T>(
    pause: Duration,
    mut publish: impl FnMut() -> Result<T>,
) -> Result<T> {
    for _ in 1..ATTEMPTS {
        match publish() {
            Err(error) if held(&error) => std::thread::sleep(pause),
            outcome => return outcome,
        }
    }
    publish()
}

fn held(error: &Error) -> bool {
    matches!(
        error.raw_os_error(),
        Some(ACCESS_DENIED | SHARING_VIOLATION)
    )
}
