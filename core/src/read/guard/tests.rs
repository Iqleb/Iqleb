use super::*;
use crate::IqlebError;
use std::io::Cursor;
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex};
use sysinfo::CGroupLimits;

fn push_u16(buf: &mut Vec<u8>, v: u16) {
    buf.extend_from_slice(&v.to_le_bytes());
}
fn push_u32(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn craft_zip(uncompressed32: u32, zip64: Option<u64>) -> Vec<u8> {
    let name = b"x";
    let mut extra: Vec<u8> = Vec::new();
    if let Some(size) = zip64 {
        push_u16(&mut extra, ZIP64_EXTRA_ID);
        push_u16(&mut extra, 8);
        extra.extend_from_slice(&size.to_le_bytes());
    }

    let mut buf = Vec::new();
    push_u32(&mut buf, 0x0403_4b50);
    buf.extend_from_slice(&[20, 0, 0, 0, 0, 0, 0, 0]);
    buf.extend_from_slice(&[0, 0]);
    push_u32(&mut buf, 0);
    push_u32(&mut buf, 0);
    push_u32(&mut buf, 0);
    push_u16(&mut buf, name.len() as u16);
    push_u16(&mut buf, 0);
    buf.extend_from_slice(name);

    let cd_offset = buf.len() as u32;
    push_u32(&mut buf, CENTRAL_HEADER_SIG);
    buf.extend_from_slice(&[20, 0, 20, 0, 0, 0, 0, 0]);
    buf.extend_from_slice(&[0, 0, 0, 0]);
    push_u32(&mut buf, 0);
    push_u32(&mut buf, 0);
    push_u32(&mut buf, uncompressed32);
    push_u16(&mut buf, name.len() as u16);
    push_u16(&mut buf, extra.len() as u16);
    push_u16(&mut buf, 0);
    buf.extend_from_slice(&[0, 0, 0, 0]);
    push_u32(&mut buf, 0);
    push_u32(&mut buf, 0);
    buf.extend_from_slice(name);
    buf.extend_from_slice(&extra);
    let cd_size = buf.len() as u32 - cd_offset;

    push_u32(&mut buf, EOCD_SIG);
    buf.extend_from_slice(&[0, 0, 0, 0]);
    push_u16(&mut buf, 1);
    push_u16(&mut buf, 1);
    push_u32(&mut buf, cd_size);
    push_u32(&mut buf, cd_offset);
    push_u16(&mut buf, 0);
    buf
}

fn total(bytes: &[u8], limit: u64) -> Option<u64> {
    let mut cur = Cursor::new(bytes);
    zip_uncompressed_total(&mut cur, bytes.len() as u64, limit).unwrap()
}

#[test]
fn classic_uncompressed_size_is_summed() {
    let zip = craft_zip(3 * 1024 * 1024 * 1024 - 1, None);
    assert_eq!(total(&zip, u64::MAX), Some(3 * 1024 * 1024 * 1024 - 1));
}

#[test]
fn zip64_extra_field_overrides_sentinel() {
    let huge = 100 * 1024 * 1024 * 1024;
    let zip = craft_zip(SENTINEL_32, Some(huge));
    assert_eq!(total(&zip, u64::MAX), Some(huge));
}

#[test]
fn legacy_excel_memory_budget_scales_with_available_ram() {
    let mib = 1024 * 1024;
    assert_eq!(memory_budget_from_available_memory(0), 64 * mib);
    assert_eq!(memory_budget_from_available_memory(255 * mib), 64 * mib);
    assert_eq!(memory_budget_from_available_memory(256 * mib), 64 * mib);
    assert_eq!(
        memory_budget_from_available_memory(16 * 1024 * mib),
        4 * 1024 * mib
    );
}

#[test]
fn unreadable_host_memory_is_not_a_measured_budget() {
    assert_eq!(memory_budget_from_readings(0, 0, None, None), None);
}

#[test]
fn unreadable_ram_still_honours_a_readable_nested_cgroup() {
    let gib = 1024 * 1024 * 1024;
    assert_eq!(
        memory_budget_from_readings(0, 0, None, Some(8 * gib)),
        Some(2 * gib)
    );
}

#[test]
fn readable_memory_budget_is_unchanged() {
    let gib = 1024 * 1024 * 1024;
    assert_eq!(
        memory_budget_from_readings(16 * gib, 16 * gib, None, None),
        Some(4 * gib)
    );
    assert_eq!(
        memory_budget_from_readings(16 * gib, 16 * gib, cgroup(gib, gib / 2, gib / 2), None),
        Some(gib / 8)
    );
    assert_eq!(
        memory_budget_from_readings(16 * gib, 16 * gib, None, Some(gib)),
        Some(gib / 4)
    );
    assert_eq!(
        memory_budget_from_readings(16 * gib, 0, None, None),
        Some(MIN_DECOMPRESSED_BYTES)
    );
}

#[test]
fn system_memory_budget_retains_the_floor() {
    assert!(measured_memory_budget().unwrap_or(MIN_DECOMPRESSED_BYTES) >= MIN_DECOMPRESSED_BYTES);
}

fn cgroup(total_memory: u64, free_memory: u64, rss: u64) -> Option<CGroupLimits> {
    Some(CGroupLimits {
        total_memory,
        free_memory,
        rss,
        ..CGroupLimits::default()
    })
}

#[test]
fn cgroup_limits_cap_the_budget_input() {
    let gib = 1024 * 1024 * 1024;
    assert_eq!(
        cgroup_capped_available_memory(16 * gib, cgroup(gib, gib / 2, gib / 2)),
        gib / 2
    );
    assert_eq!(
        cgroup_capped_available_memory(16 * gib, cgroup(gib, 0, gib)),
        0
    );
    assert_eq!(
        cgroup_capped_available_memory(16 * gib, cgroup(32 * gib, 32 * gib, 0)),
        16 * gib
    );
    assert_eq!(cgroup_capped_available_memory(16 * gib, None), 16 * gib);
}

#[test]
fn page_cache_does_not_count_against_a_memory_limited_cgroup() {
    let limit = 14_345_912_320;
    let usage = 12_914_700_288;
    let rss = 391_745_536;
    assert_eq!(
        cgroup_capped_available_memory(14_742 * 1024 * 1024, cgroup(limit, limit - usage, rss)),
        limit - rss
    );
}

#[test]
fn only_one_legacy_range_can_hold_the_admission_slot() {
    let slot = Arc::new(LegacyReaderSlot {
        occupied: Mutex::new(false),
        available: Condvar::new(),
    });
    let first = slot.acquire();
    let (started_tx, started_rx) = std::sync::mpsc::channel();
    let (acquired_tx, acquired_rx) = std::sync::mpsc::channel();
    let waiting_slot = slot.clone();
    let worker = std::thread::spawn(move || {
        started_tx.send(()).unwrap();
        let _second = waiting_slot.acquire();
        acquired_tx.send(()).unwrap();
    });

    started_rx.recv().unwrap();
    assert!(
        acquired_rx
            .recv_timeout(std::time::Duration::from_millis(50))
            .is_err(),
        "a second legacy range must wait for the first to drop"
    );
    drop(first);
    acquired_rx
        .recv_timeout(std::time::Duration::from_secs(1))
        .expect("the waiting legacy range must proceed after release");
    worker.join().unwrap();
}

#[test]
fn legacy_zip_limit_tracks_the_memory_budget() {
    let gib = 1024_u64 * 1024 * 1024;
    let zip = craft_zip(u32::try_from(3 * gib).unwrap(), None);
    assert!(total(&zip, 2 * gib).unwrap() > 2 * gib);
    assert!(total(&zip, 4 * gib).unwrap() <= 4 * gib);
}

#[test]
fn non_zip_bytes_pass_through() {
    assert_eq!(total(b"not a zip file at all, just bytes...", 1), None);
}

#[test]
fn human_bytes_reads_naturally() {
    assert_eq!(human_bytes(512), "512 B");
    assert_eq!(human_bytes(1024), "1.0 KiB");
    assert_eq!(human_bytes(3 * 1024 * 1024 * 1024), "3.0 GiB");
}

#[test]
fn expansion_constants_are_what_they_are() {
    assert_eq!(MAX_DECOMPRESSION_RATIO, 500);
    assert_eq!(MIN_DECOMPRESSED_BYTES, 64 * 1024 * 1024);
    assert_eq!(ZSTD_MAX_WINDOW_LOG, 27);
    assert_eq!(XZ_LZMA_MAX_MEMORY, 128 * 1024 * 1024);
}

#[test]
fn expansion_ceiling_takes_the_larger_of_floor_and_ratio() {
    assert_eq!(expansion_ceiling(1024), MIN_DECOMPRESSED_BYTES);
    let crossover = MIN_DECOMPRESSED_BYTES / MAX_DECOMPRESSION_RATIO;
    assert_eq!(expansion_ceiling(crossover), MIN_DECOMPRESSED_BYTES);
    assert_eq!(
        expansion_ceiling(crossover + 1),
        (crossover + 1) * MAX_DECOMPRESSION_RATIO
    );
    let gb = 1024 * 1024 * 1024;
    assert_eq!(expansion_ceiling(gb), 500 * gb);
}

#[test]
fn expansion_ceiling_is_safe_at_the_extremes() {
    assert_eq!(expansion_ceiling(0), MIN_DECOMPRESSED_BYTES);
    assert_eq!(expansion_ceiling(u64::MAX), u64::MAX);
}

fn unrelated() -> IqlebError {
    IqlebError::EmptyInput {
        path: "x".into(),
        detail: crate::detail::Detail::None,
    }
}

#[test]
fn a_trip_is_parked_on_its_own_slot_and_promoted_from_it() {
    let trip = ExpansionTrip::default();
    assert_eq!(trip.promote(unrelated()).kind(), "empty-input");
    assert!(!trip.tripped());

    let io = trip.raise(Path::new("bomb.csv.gz"), 70_000_000, 67_108_864);
    assert_eq!(io.kind(), std::io::ErrorKind::InvalidData);
    assert!(io.get_ref().is_some_and(|e| e
        .downcast_ref::<IqlebError>()
        .is_some_and(|e| e.kind() == "decompression-bomb")));

    assert!(trip.tripped());
    let promoted = trip.promote(unrelated());
    assert_eq!(promoted.kind(), "decompression-bomb");
    assert!(promoted.to_string().contains("expands to over 66.8 MiB"));
    assert!(promoted.to_string().contains("above the 64.0 MiB"));
}

#[test]
fn promoting_twice_yields_the_same_first_rejection() {
    let trip = ExpansionTrip::default();
    let _ = trip.raise(Path::new("bomb.csv.gz"), 70_000_000, 67_108_864);
    let _ = trip.raise(Path::new("bomb.csv.gz"), 90_000_000, 67_108_864);
    for _ in 0..3 {
        let promoted = trip.promote(unrelated());
        assert_eq!(promoted.kind(), "decompression-bomb");
        assert!(promoted.to_string().contains("expands to over 66.8 MiB"));
    }
}

#[test]
fn one_readers_trip_is_invisible_to_another() {
    let bombed = ExpansionTrip::default();
    let innocent = ExpansionTrip::default();
    let _ = bombed.raise(Path::new("bomb.csv.gz"), 70_000_000, 67_108_864);

    assert_eq!(bombed.promote(unrelated()).kind(), "decompression-bomb");
    assert_eq!(innocent.promote(unrelated()).kind(), "empty-input");
    assert!(!innocent.tripped());
}

#[test]
fn a_cloned_handle_sees_the_same_trip() {
    let held_by_reader = ExpansionTrip::default();
    let held_by_mapper = held_by_reader.clone();
    let _ = held_by_reader.raise(Path::new("bomb.csv.zst"), 70_000_000, 67_108_864);
    assert!(held_by_mapper.tripped());
    assert_eq!(
        held_by_mapper.promote(unrelated()).kind(),
        "decompression-bomb"
    );
}
