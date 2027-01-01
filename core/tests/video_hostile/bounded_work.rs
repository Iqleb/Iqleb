use std::cell::Cell;

use iqleb_core::video::{Container, VideoLimits};
use iqleb_core::ConversionCancellation;

use super::support::*;

const SMALL: usize = 500;
const LARGE: usize = SMALL * 8;

fn measured(bytes: &[u8], extension: &str, target: Container) -> (usize, usize, u64) {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join(format!("in.{extension}"));
    std::fs::write(&input, bytes).unwrap();
    let output = dir.path().join(format!("out.{}", target.name()));
    let calls = Cell::new(0_usize);
    let last = Cell::new(0_u64);
    let report = run_file(
        &input,
        &output,
        target,
        &VideoLimits::default(),
        &ConversionCancellation::new(),
        |progress| {
            assert!(progress.presented_micros >= last.get());
            last.set(progress.presented_micros);
            calls.set(calls.get() + 1);
        },
    )
    .unwrap();
    (report.peak_memory_bytes, calls.get(), report.output_bytes)
}

fn mp4_run(count: usize, target: Container) -> (usize, usize, u64) {
    measured(&Mp4::samples(count, 40).build(), "mp4", target)
}

fn mkv_run(count: usize, target: Container) -> (usize, usize, u64) {
    measured(&long_mkv(count).build(), "mkv", target)
}

const READER_BYTES_PER_PACKET: usize = 64;
const WRITER_BYTES_PER_PACKET: usize = 64;

#[test]
fn matroska_memory_grows_only_by_the_writer_index_per_packet() {
    for target in [Container::Mp4, Container::Mov, Container::Mkv] {
        let (small, _, small_out) = mkv_run(SMALL, target);
        let (large, _, large_out) = mkv_run(LARGE, target);
        assert!(
            large <= small + (LARGE - SMALL) * WRITER_BYTES_PER_PACKET,
            "{target:?}: {small} bytes at {SMALL} packets, {large} at {LARGE}"
        );
        assert!(
            large_out <= small_out * 9,
            "{target:?}: {small_out} then {large_out}"
        );
    }
}

#[test]
fn mp4_memory_grows_only_by_the_table_entries_per_packet() {
    for target in [Container::Mp4, Container::Mkv, Container::WebM] {
        let (small, _, small_out) = mp4_run(SMALL, target);
        let (large, _, large_out) = mp4_run(LARGE, target);
        let per_packet = READER_BYTES_PER_PACKET + WRITER_BYTES_PER_PACKET;
        assert!(
            large <= small + (LARGE - SMALL) * per_packet,
            "{target:?}: {small} bytes at {SMALL} packets, {large} at {LARGE}"
        );
        assert!(
            large_out <= small_out * 9,
            "{target:?}: {small_out} then {large_out}"
        );
    }
}

#[test]
fn progress_calls_do_not_grow_with_the_packet_count() {
    for target in [Container::Mp4, Container::Mkv] {
        let (_, small, _) = mp4_run(SMALL, target);
        let (_, large, _) = mp4_run(LARGE, target);
        assert!(
            small >= 4 && large >= 4,
            "{small} and {large} progress calls"
        );
        assert!(large <= small * 8, "{small} then {large} progress calls");
        let (_, small, _) = mkv_run(SMALL, Container::Mp4);
        let (_, large, _) = mkv_run(LARGE, Container::Mp4);
        assert!(large <= small * 8, "{small} then {large} progress calls");
    }
}

#[test]
fn two_hundred_thousand_empty_samples_convert() {
    let count = 200_000;
    let mut mp4 = Mp4::samples(count, 0);
    mp4.chunks = Some(vec![Mp4::payload_offset(); count]);
    let outcome = convert_bytes(&mp4.build(), "mp4", Container::Mkv);
    assert_eq!(outcome.result.unwrap().packets_copied, count as u64);
}
