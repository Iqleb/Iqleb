use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};

use iqleb_core::ConversionCancellation;

use super::inputs::*;
use super::support::*;
use crate::common::parallel;
use crate::common::unqueued::{convert, convert_with_cancellation};

const FRAMES: usize = 300_000;

#[test]
fn cancelling_at_every_progress_step_publishes_nothing_and_leaves_no_staging_file() {
    let inputs = READERS.map(|reader| (reader, input(reader, FRAMES)));
    let routes: Vec<_> = inputs
        .iter()
        .flat_map(|(reader, bytes)| {
            reader
                .targets()
                .into_iter()
                .map(move |to| (*reader, bytes, to, AtomicUsize::new(0)))
        })
        .collect();
    parallel::for_each(&routes, |(reader, bytes, to, calls)| {
        let (finished, _, total) = cancelled_at(bytes, reader.extension(), *to, usize::MAX);
        assert!(finished.is_ok(), "{reader:?} to {to:?}");
        assert!(total >= 4, "{reader:?}: {total} progress calls");
        calls.store(total, Ordering::Relaxed);
    });
    let steps: Vec<_> = routes
        .iter()
        .flat_map(|(reader, bytes, to, calls)| {
            (1..calls.load(Ordering::Relaxed)).map(move |step| (*reader, *bytes, *to, step))
        })
        .collect();
    parallel::for_each(&steps, |&(reader, bytes, to, step)| {
        let extension_in = reader.extension();
        let (result, left, _) = cancelled_at(bytes, extension_in, to, step);
        let error = result.expect_err(&format!("{reader:?} to {to:?} step {step}"));
        assert_eq!(error.kind(), "cancelled", "{reader:?} step {step}");
        assert_eq!(
            left,
            [format!("in.{extension_in}")],
            "{reader:?} to {to:?} step {step}"
        );
    });
}

#[test]
fn cancelling_after_the_commit_cannot_undo_the_published_file() {
    for reader in READERS {
        let bytes = input(reader, FRAMES);
        for to in reader.targets() {
            let (_, _, total) = cancelled_at(&bytes, reader.extension(), to, usize::MAX);
            let (result, left, _) = cancelled_at(&bytes, reader.extension(), to, total);
            assert!(result.is_ok(), "{reader:?} to {to:?}");
            assert_eq!(left.len(), 2, "{reader:?} to {to:?}");
        }
    }
}

#[test]
fn a_cancellation_raised_before_the_first_step_publishes_nothing() {
    for reader in READERS {
        let bytes = input(reader, 4_000);
        for to in reader.targets() {
            let dir = tempfile::tempdir().unwrap();
            let input = write_file(dir.path(), &format!("in.{}", reader.extension()), &bytes);
            let output = dir.path().join(format!("out.{}", extension(to)));
            let cancellation = ConversionCancellation::new();
            cancellation.cancel();
            let error =
                convert_with_cancellation(&input, &output, &options(to), &cancellation, |_| {})
                    .unwrap_err();
            assert_eq!(error.kind(), "cancelled", "{reader:?} to {to:?}");
            assert_eq!(names(dir.path()).len(), 1, "{reader:?} to {to:?}");
        }
    }
}

#[test]
fn progress_never_goes_backwards_in_any_route() {
    for reader in READERS {
        let bytes = input(reader, FRAMES);
        for to in reader.targets() {
            let dir = tempfile::tempdir().unwrap();
            let input = write_file(dir.path(), &format!("in.{}", reader.extension()), &bytes);
            let output = dir.path().join(format!("out.{}", extension(to)));
            let last = Cell::new(0_u64);
            let calls = Cell::new(0);
            let report = convert(&input, &output, &options(to), |progress| {
                let read = progress.bytes_read.unwrap();
                assert!(
                    read >= last.get(),
                    "{reader:?}: {read} after {}",
                    last.get()
                );
                last.set(read);
                calls.set(calls.get() + 1);
            })
            .unwrap();
            assert!(calls.get() >= 4, "{reader:?} to {to:?}");
            assert_eq!(last.get(), report.input_bytes, "{reader:?} to {to:?}");
        }
    }
}
