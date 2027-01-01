use std::cell::Cell;
use std::time::Duration;

use iqleb_core::video::{Container, VideoLimits};
use iqleb_core::ConversionCancellation;

use super::support::*;
use crate::common::dirs::names as names_in;

fn inputs() -> Vec<(Vec<u8>, &'static str, Vec<Container>)> {
    vec![
        (
            Mp4::samples(2000, 40).build(),
            "mp4",
            vec![Container::Mp4, Container::Mkv, Container::WebM],
        ),
        (
            long_mkv(2000).build(),
            "mkv",
            vec![Container::Mp4, Container::Mov, Container::Mkv],
        ),
    ]
}

fn cancelling_at(
    bytes: &[u8],
    extension: &str,
    target: Container,
    step: usize,
) -> (Outcome, usize) {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join(format!("in.{extension}"));
    std::fs::write(&input, bytes).unwrap();
    let output = dir.path().join(format!("out.{}", target.name()));
    let cancellation = ConversionCancellation::new();
    let calls = Cell::new(0_usize);
    let result = run_file(
        &input,
        &output,
        target,
        &VideoLimits::default(),
        &cancellation,
        |_| {
            calls.set(calls.get() + 1);
            if calls.get() == step {
                cancellation.cancel();
            }
        },
    );
    (
        Outcome {
            dir,
            input,
            output,
            result,
        },
        calls.get(),
    )
}

#[test]
fn cancelling_at_every_progress_step_publishes_nothing_and_leaves_no_staging_file() {
    for (bytes, extension, targets) in inputs() {
        for target in targets {
            let (finished, total) = cancelling_at(&bytes, extension, target, usize::MAX);
            finished.result.unwrap();
            assert!(total >= 4, "{extension}: {total} progress calls");
            for step in 1..total {
                let (outcome, _) = cancelling_at(&bytes, extension, target, step);
                let what = format!("{extension} into {target:?} at step {step}");
                assert_refused_with(&outcome, "cancelled", &what);
                assert!(!outcome.output.exists(), "{what}");
            }
        }
    }
}

#[test]
fn cancelling_with_the_last_progress_report_cannot_undo_the_published_file() {
    for (bytes, extension, targets) in inputs() {
        for target in targets {
            let (_, total) = cancelling_at(&bytes, extension, target, usize::MAX);
            let (outcome, _) = cancelling_at(&bytes, extension, target, total);
            outcome.result.as_ref().unwrap();
            assert!(outcome.output.exists());
            assert_eq!(outcome.left().len(), 2);
        }
    }
}

#[test]
fn a_token_cancelled_before_the_start_reads_and_writes_nothing() {
    for (bytes, extension, targets) in inputs() {
        for target in targets {
            let dir = tempfile::tempdir().unwrap();
            let input = dir.path().join(format!("in.{extension}"));
            std::fs::write(&input, &bytes).unwrap();
            let output = dir.path().join(format!("out.{}", target.name()));
            let cancellation = ConversionCancellation::new();
            cancellation.cancel();
            let error = run_file(
                &input,
                &output,
                target,
                &VideoLimits::default(),
                &cancellation,
                |_| {},
            )
            .unwrap_err();
            assert_eq!(error.kind(), "cancelled");
            assert_eq!(names_in(dir.path()), [format!("in.{extension}")]);
        }
    }
}

#[test]
fn cancelling_from_another_thread_at_any_moment_leaves_the_input_or_a_whole_output() {
    for (bytes, extension, targets) in inputs() {
        let target = targets[1];
        for delay in (0..40).map(|n| Duration::from_micros(n * 700)) {
            let dir = tempfile::tempdir().unwrap();
            let input = dir.path().join(format!("in.{extension}"));
            std::fs::write(&input, &bytes).unwrap();
            let output = dir.path().join(format!("out.{}", target.name()));
            let cancellation = ConversionCancellation::new();
            let token = cancellation.clone();
            let canceller = std::thread::spawn(move || {
                std::thread::sleep(delay);
                token.cancel();
            });
            let result = run_file(
                &input,
                &output,
                target,
                &VideoLimits::default(),
                &cancellation,
                |_| {},
            );
            canceller.join().unwrap();
            match result {
                Ok(report) => {
                    assert_eq!(names_in(dir.path()).len(), 2, "{delay:?}");
                    let (_, packets) = read_all(&output, &VideoLimits::default()).unwrap();
                    assert_eq!(packets.len() as u64, report.packets_copied, "{delay:?}");
                }
                Err(error) => {
                    assert_eq!(error.kind(), "cancelled", "{delay:?}");
                    assert_eq!(
                        names_in(dir.path()),
                        [format!("in.{extension}")],
                        "{delay:?}"
                    );
                }
            }
        }
    }
}
