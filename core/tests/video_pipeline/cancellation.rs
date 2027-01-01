use iqleb_core::ConversionCancellation;

use super::support::*;

#[test]
fn cancelling_after_the_first_report_stops_the_next_read_and_publishes_nothing() {
    let (dir, input, output) = prepare(&standard_info(), &standard_packets(240, false), &[]);
    let cancellation = ConversionCancellation::new();
    let run = Run {
        cancellation: cancellation.clone(),
        ..Run::default()
    };
    let mut demuxer = TestDemuxer::open(&input);
    let error = run
        .execute(
            &input,
            &output,
            &mut demuxer,
            &mut TestMuxer::new(),
            |progress| {
                if progress.presented_micros > 0 {
                    cancellation.cancel();
                }
            },
        )
        .unwrap_err();

    assert_eq!(error.kind(), "cancelled");
    assert!(
        error.to_string().contains("was cancelled at the"),
        "{error}"
    );
    assert!(demuxer.reads < 100);
    assert_eq!(names(dir.path()), ["in.tv"]);
}

#[test]
fn cancelling_before_the_start_reads_nothing_and_creates_nothing() {
    let (dir, input, output) = prepare(&standard_info(), &standard_packets(12, false), &[]);
    let cancellation = ConversionCancellation::new();
    cancellation.cancel();
    let run = Run {
        cancellation,
        ..Run::default()
    };
    let mut demuxer = TestDemuxer::open(&input);
    let mut muxer = TestMuxer::new();
    let error = run
        .execute(&input, &output, &mut demuxer, &mut muxer, |_| {})
        .unwrap_err();

    assert_eq!(error.kind(), "cancelled");
    assert_eq!(demuxer.reads, 0);
    assert!(muxer.begun.is_none());
    assert_eq!(names(dir.path()), ["in.tv"]);
}

#[test]
fn cancelling_while_muxing_stops_at_the_encode_checkpoint() {
    let (dir, input, output) = prepare(&standard_info(), &standard_packets(240, false), &[]);
    let cancellation = ConversionCancellation::new();
    let run = Run {
        cancellation: cancellation.clone(),
        ..Run::default()
    };
    let mut muxer = TestMuxer::new();
    let mut seen = 0;
    let error = run
        .execute_file(&input, &output, &mut muxer, |progress| {
            seen += 1;
            if progress.presented_micros > 1_000_000 {
                cancellation.cancel();
            }
        })
        .unwrap_err();

    assert_eq!(error.kind(), "cancelled");
    assert!(seen > 1);
    assert_eq!(names(dir.path()), ["in.tv"]);
}

#[test]
fn cancelling_at_the_commit_leaves_an_existing_destination_untouched() {
    let (dir, input, output) = prepare(&standard_info(), &standard_packets(12, false), &[]);
    std::fs::write(&output, b"keep me").unwrap();
    let cancellation = ConversionCancellation::new();
    let run = Run {
        cancellation: cancellation.clone(),
        ..Run::default()
    };
    let mut muxer = TestMuxer::new();
    muxer.cancel_in_finish = Some(cancellation);
    let error = run
        .execute_file(&input, &output, &mut muxer, |_| {})
        .unwrap_err();

    assert_eq!(error.kind(), "cancelled");
    assert!(error.to_string().contains("commit checkpoint"), "{error}");
    assert_eq!(std::fs::read(&output).unwrap(), b"keep me");
    assert_eq!(names(dir.path()), ["in.tv", "out.tv"]);
}
