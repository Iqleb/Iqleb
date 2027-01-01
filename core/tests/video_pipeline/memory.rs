use iqleb_core::video::VideoLimits;

use super::support::*;

fn run(budget: usize) -> Run<'static> {
    Run {
        limits: VideoLimits {
            memory_bytes: Some(budget),
            ..VideoLimits::default()
        },
        ..Run::default()
    }
}

#[test]
fn a_muxer_working_set_above_the_budget_is_refused_before_any_packet_is_read() {
    let (dir, input, output) = prepare(&standard_info(), &standard_packets(12, false), &[]);
    let mut muxer = TestMuxer::new();
    muxer.working_set = 2 << 20;
    let mut demuxer = TestDemuxer::open(&input);
    let error = run(1 << 20)
        .execute(&input, &output, &mut demuxer, &mut muxer, |_| {})
        .unwrap_err();

    assert_eq!(error.kind(), "video-needs-memory");
    assert_eq!(
        error.to_string(),
        format!(
            "Converting '{}' needs about 2.0 MiB of working memory, above the 1.0 MiB this run may use. Free memory or raise IQLEB_MEMORY_BUDGET_MB, then try again.",
            input.display()
        )
    );
    assert_eq!(demuxer.reads, 0);
    assert_eq!(names(dir.path()), ["in.tv"]);
}

#[test]
fn memory_follows_the_queue_and_never_the_file_length() {
    let small = convert(
        &standard_info(),
        &standard_packets(30, false),
        &Run::default(),
    )
    .result
    .unwrap();
    let large = convert(
        &standard_info(),
        &standard_packets(600, false),
        &Run::default(),
    )
    .result
    .unwrap();

    assert!(large.peak_memory_bytes <= small.peak_memory_bytes + 64);
    assert!(small.peak_memory_bytes > 0);
}

#[test]
fn a_packet_that_grows_the_queue_past_the_budget_stops_the_conversion() {
    let mut packets = standard_packets(12, false);
    packets[4].data = vec![0; 64 << 10];
    let converted = convert(&standard_info(), &packets, &run(32 << 10));

    assert_eq!(refusal_kind(&converted.result), "video-needs-memory");
    assert!(!converted.output.exists());
}

#[test]
fn a_budget_just_above_the_peak_converts() {
    let report = convert(
        &standard_info(),
        &standard_packets(30, false),
        &Run::default(),
    )
    .result
    .unwrap();
    convert(
        &standard_info(),
        &standard_packets(30, false),
        &run(report.peak_memory_bytes),
    )
    .result
    .unwrap();
    let converted = convert(
        &standard_info(),
        &standard_packets(30, false),
        &run(report.peak_memory_bytes - 1),
    );

    assert_eq!(refusal_kind(&converted.result), "video-needs-memory");
}
