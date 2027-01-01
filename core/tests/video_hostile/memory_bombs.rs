#![cfg(target_os = "linux")]

use crate::common::address_space::cap_address_space_above_current;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use iqleb_core::video::Container;

use super::support::*;
use super::timestamps::fragmented;

const CHILD_ENV: &str = "IQLEB_VIDEO_HOSTILE_CHILD";
const HEADROOM: u64 = 512 * 1024 * 1024;
const TIME_BOUND: Duration = Duration::from_secs(20);

fn in_capped_child(name: &str, extension: &str, bytes: Vec<u8>, check: impl Fn(&Path, &str)) {
    if let Ok(path) = std::env::var(CHILD_ENV) {
        std::thread::spawn(|| {
            std::thread::sleep(TIME_BOUND);
            eprintln!("the time bound of {TIME_BOUND:?} passed");
            std::process::exit(1);
        });
        cap_address_space_above_current(HEADROOM);
        check(Path::new(&path), extension);
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(format!("input.{extension}"));
    std::fs::write(&path, bytes).unwrap();
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--include-ignored", "--nocapture"])
        .env(CHILD_ENV, &path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{name} did not finish cleanly ({:?}):\n{}{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn refused_in_the_headroom(path: &Path, extension: &str, target: Container, kind: &str) {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join(format!("out.{}", target.name()));
    let limits = limited(|l| l.memory_bytes = Some(64 << 20));
    let result = run_file(
        path,
        &output,
        target,
        &limits,
        &iqleb_core::ConversionCancellation::new(),
        |_| {},
    );
    let error = result.expect_err(&format!("{extension} bomb converted"));
    assert_eq!(error.kind(), kind, "{error}");
    assert!(!output.exists());
}

#[test]
fn a_track_run_declaring_four_billion_samples_in_no_bytes_is_refused_within_the_headroom() {
    let mut traf = full(b"tfhd", 0, 0, &1_u32.to_be_bytes());
    traf.extend(full(b"trun", 0, 0, &u32::MAX.to_be_bytes()));
    let mut moof = full(b"mfhd", 0, 0, &1_u32.to_be_bytes());
    moof.extend(bx(b"traf", &traf));
    in_capped_child(
        "video_hostile::memory_bombs::a_track_run_declaring_four_billion_samples_in_no_bytes_is_refused_within_the_headroom",
        "mp4",
        fragmented(&[bx(b"moof", &moof)]),
        |path, extension| refused_as_needing_memory(path, extension, Container::Mkv),
    );
}

#[test]
fn a_sample_table_of_sixteen_million_empty_samples_is_refused_within_the_headroom() {
    let count = 16_u32 << 20;
    let mut mp4 = Mp4::samples(1, 0);
    mp4.sizes = Sizes::Table(vec![0; count as usize]);
    mp4.stts = vec![(count, 40)];
    mp4.stsc = vec![(1, u32::MAX, 1)];
    mp4.chunks = Some(vec![Mp4::payload_offset()]);
    in_capped_child(
        "video_hostile::memory_bombs::a_sample_table_of_sixteen_million_empty_samples_is_refused_within_the_headroom",
        "mp4",
        mp4.build(),
        |path, extension| refused_as_needing_memory(path, extension, Container::Mkv),
    );
}

#[test]
fn a_header_compression_prefix_repeated_across_a_lace_is_refused_within_the_headroom() {
    let mut mkv = Mkv::new();
    mkv.track_extra = strip_encoding(&vec![0xAB; 4 << 20]);
    let mut payload = vec![255_u8];
    payload.extend([0; 255]);
    mkv.clusters = vec![cluster(0, &[simple_block(1, 0, 0x82, &payload)])];
    in_capped_child(
        "video_hostile::memory_bombs::a_header_compression_prefix_repeated_across_a_lace_is_refused_within_the_headroom",
        "mkv",
        mkv.build(),
        |path, extension| {
            refused_in_the_headroom(path, extension, Container::Mp4, "read-failed")
        },
    );
}

fn refused_as_needing_memory(path: &Path, extension: &str, target: Container) {
    refused_in_the_headroom(path, extension, target, "video-needs-memory");
}

#[test]
fn two_million_empty_track_entries_are_refused_within_the_headroom() {
    let mut mkv = Mkv::with_blocks(&frames(4, 50));
    mkv.empty_tracks = 2_000_000;
    in_capped_child(
        "video_hostile::memory_bombs::two_million_empty_track_entries_are_refused_within_the_headroom",
        "mkv",
        mkv.build(),
        |path, extension| refused_as_needing_memory(path, extension, Container::Mp4),
    );
}

#[test]
fn four_million_empty_chapter_atoms_are_refused_within_the_headroom() {
    let atoms: Vec<u8> = (0..4_000_000).flat_map(|_| [0xB6, 0x80]).collect();
    let mut mkv = Mkv::with_blocks(&frames(4, 50));
    mkv.header_extra = el(0x1043_A770, &el(0x45B9, &atoms));
    in_capped_child(
        "video_hostile::memory_bombs::four_million_empty_chapter_atoms_are_refused_within_the_headroom",
        "mkv",
        mkv.build(),
        |path, extension| refused_as_needing_memory(path, extension, Container::Mkv),
    );
}

#[test]
fn two_million_empty_attachments_are_refused_within_the_headroom() {
    let files: Vec<u8> = (0..2_000_000).flat_map(|_| [0x61, 0xA7, 0x80]).collect();
    let mut mkv = Mkv::with_blocks(&frames(4, 50));
    mkv.header_extra = el(0x1941_A469, &files);
    in_capped_child(
        "video_hostile::memory_bombs::two_million_empty_attachments_are_refused_within_the_headroom",
        "mkv",
        mkv.build(),
        |path, extension| refused_as_needing_memory(path, extension, Container::Mkv),
    );
}

#[test]
fn three_million_empty_track_boxes_are_refused_within_the_headroom() {
    let mut mp4 = Mp4::samples(4, 50);
    mp4.extra_moov = (0..3_000_000).flat_map(|_| bx(b"trak", &[])).collect();
    in_capped_child(
        "video_hostile::memory_bombs::three_million_empty_track_boxes_are_refused_within_the_headroom",
        "mp4",
        mp4.build(),
        |path, extension| refused_as_needing_memory(path, extension, Container::Mkv),
    );
}
