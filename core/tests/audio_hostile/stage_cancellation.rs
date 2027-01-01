use std::cell::Cell;

use super::support::extension as extension_of;
use super::support::*;
use crate::common::unqueued::convert;

const FRAMES: usize = 300_000;

fn inputs() -> Vec<(Vec<u8>, &'static str)> {
    vec![
        (wav_file(1, FRAMES), "wav"),
        (aiff_file(1, FRAMES), "aiff"),
        (flac_file(1, FRAMES), "flac"),
    ]
}

#[test]
fn cancelling_at_every_progress_step_publishes_nothing_and_leaves_no_staging_file() {
    for (bytes, extension) in inputs() {
        for to in targets(extension) {
            let (finished, _, total) = cancelled_at(&bytes, extension, to, usize::MAX);
            assert!(finished.is_ok());
            assert!(total >= 4, "{extension}: {total} progress calls");
            for step in 1..total {
                let (result, left, _) = cancelled_at(&bytes, extension, to, step);
                let error = result.expect_err(&format!("{extension} step {step}"));
                assert_eq!(error.kind(), "cancelled", "{extension} step {step}");
                assert_eq!(left, [format!("in.{extension}")], "{extension} step {step}");
            }
        }
    }
}

#[test]
fn cancelling_after_the_commit_cannot_undo_the_published_file() {
    for (bytes, extension) in inputs() {
        for to in targets(extension) {
            let (_, _, total) = cancelled_at(&bytes, extension, to, usize::MAX);
            let (result, left, _) = cancelled_at(&bytes, extension, to, total);
            assert!(result.is_ok());
            assert_eq!(left.len(), 2);
        }
    }
}

#[test]
fn progress_never_goes_backwards_in_any_route() {
    for (bytes, extension) in inputs() {
        for to in targets(extension) {
            let dir = tempfile::tempdir().unwrap();
            let input = dir.path().join(format!("in.{extension}"));
            std::fs::write(&input, &bytes).unwrap();
            let output = dir.path().join(format!("out.{}", extension_of(to)));
            let last = Cell::new(0_u64);
            let calls = Cell::new(0);
            let report = convert(&input, &output, &options(to), |progress| {
                let read = progress.bytes_read.unwrap();
                assert!(
                    read >= last.get(),
                    "{extension}: {read} after {}",
                    last.get()
                );
                last.set(read);
                calls.set(calls.get() + 1);
            })
            .unwrap();
            assert!(calls.get() >= 4);
            assert_eq!(last.get(), report.input_bytes);
        }
    }
}
