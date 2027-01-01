use std::time::Duration;

use super::progress_line;

#[test]
fn the_estimate_appears_only_after_enough_progress_and_before_the_end() {
    for (fraction, seconds, expected) in [
        (None, 30, "copying streams…"),
        (Some(0.01), 30, "copying streams · 1%"),
        (Some(0.5), 1, "copying streams · 50%"),
        (Some(0.25), 30, "copying streams · 25% · about 1m 30s left"),
        (Some(0.5), 10, "copying streams · 50% · about 10s left"),
        (Some(0.1), 1200, "copying streams · 10% · about 3h 00m left"),
        (Some(1.0), 30, "copying streams · 100%"),
    ] {
        assert_eq!(
            progress_line(fraction, Duration::from_secs(seconds)),
            expected,
            "{fraction:?} after {seconds} s"
        );
    }
}
