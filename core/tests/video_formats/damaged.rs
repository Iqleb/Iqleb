use iqleb_core::video::{Container, VideoLimits};

use super::cut_segment::{SEGMENT_SIZE, UNKNOWN_SIZE};
use super::support::*;
use crate::common::cut_file::assert_cut_is_seen;
use crate::common::parallel;

fn read_bytes(bytes: &[u8], name: &str) -> Result<usize, String> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, bytes).unwrap();
    read_all(&path, &VideoLimits::default())
        .map(|(_, packets)| packets.len())
        .map_err(|e| e.to_string())
}

#[test]
fn truncated_files_fail_cleanly_at_every_cut() {
    let positions = |name: &&str| (0..parallel::file_len(&fixture(name))).step_by(61);
    parallel::for_each_position(&FIXTURES, positions, |name, piece| {
        let bytes = std::fs::read(fixture(name)).unwrap();
        let whole = read_bytes(&bytes, name).unwrap();
        for &cut in piece {
            let packets = read_bytes(&bytes[..cut], name);
            assert_cut_is_seen(
                name.rsplit_once('.').unwrap().1,
                &bytes,
                cut,
                packets.is_err(),
            );
            assert!(packets.unwrap_or(0) <= whole, "{name} cut at {cut}");
        }
    });
}

#[test]
fn corrupted_bytes_never_panic_a_reader() {
    let positions = |name: &&str| (0..parallel::file_len(&fixture(name))).step_by(37);
    parallel::for_each_position(&FIXTURES, positions, |name, piece| {
        let bytes = std::fs::read(fixture(name)).unwrap();
        for &at in piece {
            for value in [0x00, 0xFF, 0x7F] {
                let mut damaged = bytes.clone();
                damaged[at] = value;
                let _ = read_bytes(&damaged, name);
            }
        }
    });
}

#[test]
fn a_file_that_is_neither_family_is_refused_as_damaged() {
    let error = read_bytes(b"not a movie at all, just some text", "fake.mp4").unwrap_err();
    assert!(error.contains("MP4 or MOV structure is damaged"), "{error}");
    let mut ebml = vec![0x1A, 0x45, 0xDF, 0xA3, 0x84];
    ebml.extend_from_slice(&[0x42, 0x82, 0x81, b'x']);
    let error = read_bytes(&ebml, "fake.mkv").unwrap_err();
    assert!(error.contains("not Matroska"), "{error}");
}

#[test]
fn a_damaged_source_leaves_no_output_behind() {
    let mut bytes = std::fs::read(fixture("mkv-h264-flac.mkv")).unwrap();
    bytes[SEGMENT_SIZE].copy_from_slice(&UNKNOWN_SIZE);
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("cut.mkv");
    std::fs::write(&input, &bytes[..bytes.len() * 2 / 3]).unwrap();
    let remuxed = remux(&input, Container::Mp4);
    assert!(remuxed.result.is_err());
    assert!(!remuxed.output.exists());
}
