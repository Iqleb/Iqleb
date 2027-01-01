use std::io::Write;
use std::path::Path;

use lz4_flex::frame::{FrameEncoder, FrameInfo};

use iqleb_core::{IqlebError, OutputFormat};

use super::support::run;

const END_MARK_BYTES: usize = 4;

fn frame(info: FrameInfo, body: &[u8]) -> Vec<u8> {
    let mut encoder = FrameEncoder::with_frame_info(info, Vec::new());
    encoder.write_all(body).unwrap();
    encoder.finish().unwrap()
}

fn plain_frame(body: &[u8]) -> Vec<u8> {
    frame(FrameInfo::new(), body)
}

fn convert(dir: &Path, bytes: &[u8]) -> Result<(), IqlebError> {
    let input = dir.join("data.lz4");
    std::fs::write(&input, bytes).unwrap();
    run(&input, &dir.join("out.zip"), OutputFormat::Zip).map(|_| ())
}

fn cut_short_error(bytes: &[u8]) -> IqlebError {
    let dir = tempfile::tempdir().unwrap();
    convert(dir.path(), bytes).expect_err("a cut-short frame converts")
}

fn mid_frame_cut_kind() -> &'static str {
    let bytes = plain_frame(&[7; 4096]);
    cut_short_error(&bytes[..bytes.len() / 2]).kind()
}

fn assert_refused_like_any_cut(whole: &[u8], missing: usize) {
    let error = cut_short_error(&whole[..whole.len() - missing]);
    assert_eq!(error.kind(), mid_frame_cut_kind(), "{missing}: {error}");
    assert!(
        error.to_string().contains("cut short"),
        "{missing}: {error}"
    );
}

#[test]
fn a_frame_missing_end_mark_bytes_is_refused() {
    let bytes = plain_frame(&[7; 4096]);
    for missing in 1..=END_MARK_BYTES {
        assert_refused_like_any_cut(&bytes, missing);
    }
}

#[test]
fn a_frame_with_its_complete_end_mark_reads() {
    let dir = tempfile::tempdir().unwrap();
    convert(dir.path(), &plain_frame(&[7; 4096])).unwrap();
}

#[test]
fn an_empty_frame_with_its_complete_end_mark_reads() {
    let dir = tempfile::tempdir().unwrap();
    convert(dir.path(), &plain_frame(b"")).unwrap();
}

#[test]
fn a_final_frame_missing_end_mark_bytes_is_refused_after_complete_frames() {
    let mut bytes = plain_frame(&[1; 100]);
    bytes.extend(plain_frame(&[2; 100]));
    for missing in 1..=END_MARK_BYTES {
        assert_refused_like_any_cut(&bytes, missing);
    }
}

#[test]
fn complete_frames_with_and_without_checksums_join() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = plain_frame(&[1; 100]);
    bytes.extend(frame(FrameInfo::new().content_checksum(true), &[2; 100]));
    bytes.extend(plain_frame(&[3; 100]));
    convert(dir.path(), &bytes).unwrap();
}

#[test]
fn a_checksummed_frame_cut_inside_its_end_mark_or_checksum_is_refused() {
    let bytes = frame(FrameInfo::new().content_checksum(true), &[7; 4096]);
    for missing in 1..=2 * END_MARK_BYTES {
        assert_refused_like_any_cut(&bytes, missing);
    }
}
