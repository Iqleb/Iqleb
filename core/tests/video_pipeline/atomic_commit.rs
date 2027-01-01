use iqleb_core::OnExisting;

use super::support::*;

fn staged_seen_during(run: &Run<'_>) -> (bool, Vec<String>) {
    let (dir, input, output) = prepare(&standard_info(), &standard_packets(120, false), &[]);
    let mut staged = false;
    run.execute_file(&input, &output, &mut TestMuxer::new(), |progress| {
        if progress.presented_micros > 0 && progress.presented_micros < 3_000_000 {
            assert!(!output.exists());
            staged |= names(dir.path()).iter().any(|n| n.ends_with(".iqleb-tmp"));
        }
    })
    .unwrap();
    (staged, names(dir.path()))
}

#[test]
fn the_output_appears_only_at_the_commit_from_a_staged_file() {
    let (staged, after) = staged_seen_during(&Run::default());

    assert!(staged);
    assert_eq!(after, ["in.tv", "out.tv"]);
}

#[test]
fn a_muxer_failure_publishes_nothing_keeps_the_destination_and_leaves_no_staging_file() {
    let (dir, input, output) = prepare(&standard_info(), &standard_packets(60, false), &[]);
    std::fs::write(&output, b"keep me").unwrap();
    let mut muxer = TestMuxer::new();
    muxer.fail_after = Some(10);
    let error = Run::default()
        .execute_file(&input, &output, &mut muxer, |_| {})
        .unwrap_err();

    assert_eq!(error.kind(), "write-failed");
    assert_eq!(std::fs::read(&output).unwrap(), b"keep me");
    assert_eq!(names(dir.path()), ["in.tv", "out.tv"]);
}

#[test]
fn a_file_cut_off_mid_packet_is_a_read_failure_and_publishes_nothing() {
    let (dir, input, output) = prepare(&standard_info(), &standard_packets(60, false), &[]);
    let bytes = std::fs::read(&input).unwrap();
    std::fs::write(&input, &bytes[..bytes.len() - 3]).unwrap();
    let error = Run::default()
        .execute_file(&input, &output, &mut TestMuxer::new(), |_| {})
        .unwrap_err();

    assert_eq!(error.kind(), "io");
    assert_eq!(names(dir.path()), ["in.tv"]);
}

#[test]
fn a_successful_conversion_replaces_an_existing_destination() {
    let (dir, input, output) = prepare(&standard_info(), &standard_packets(12, false), &[]);
    std::fs::write(&output, b"old").unwrap();
    Run::default()
        .execute_file(&input, &output, &mut TestMuxer::new(), |_| {})
        .unwrap();

    assert_eq!(read_back(&output).1, standard_packets(12, false));
    assert_eq!(names(dir.path()), ["in.tv", "out.tv"]);
}

#[test]
fn preserving_refuses_to_replace_an_existing_destination() {
    let (dir, input, output) = prepare(&standard_info(), &standard_packets(12, false), &[]);
    std::fs::write(&output, b"old").unwrap();
    let run = Run {
        on_existing: OnExisting::Preserve,
        ..Run::default()
    };
    let error = run
        .execute_file(&input, &output, &mut TestMuxer::new(), |_| {})
        .unwrap_err();

    assert!(error.to_string().contains("out.tv"), "{error}");
    assert_eq!(std::fs::read(&output).unwrap(), b"old");
    assert_eq!(names(dir.path()), ["in.tv", "out.tv"]);
}
