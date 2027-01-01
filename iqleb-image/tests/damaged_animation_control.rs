#[path = "support/animation_fixtures.rs"]
#[allow(dead_code)]
mod animation_fixtures;

use std::path::Path;

use animation_fixtures::{crc32, png_chunk as chunk};
use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder};
use iqleb_image::{
    decode_frame, decode_frames, decode_from_path, frame_count, read_header_from_path, ImageError,
};

const SIGNATURE_LEN: usize = 8;
const IHDR_CHUNK_LEN: usize = 25;
const ACTL_AT: usize = SIGNATURE_LEN + IHDR_CHUNK_LEN;
const ACTL_CHUNK_LEN: usize = 20;

fn flipped(bytes: &[u8], at: usize) -> Vec<u8> {
    let mut damaged = bytes.to_vec();
    damaged[at] ^= 0x55;
    damaged
}

fn resealed_actl(bytes: &[u8], frames: u32) -> Vec<u8> {
    let mut changed = bytes.to_vec();
    changed[ACTL_AT + 8..ACTL_AT + 12].copy_from_slice(&frames.to_be_bytes());
    let crc = crc32(&changed[ACTL_AT + 4..ACTL_AT + 16]);
    changed[ACTL_AT + 16..ACTL_AT + 20].copy_from_slice(&crc.to_be_bytes());
    changed
}

fn without_actl(bytes: &[u8]) -> Vec<u8> {
    [&bytes[..ACTL_AT], &bytes[ACTL_AT + ACTL_CHUNK_LEN..]].concat()
}

fn plain_png() -> Vec<u8> {
    let mut out = Vec::new();
    PngEncoder::new(&mut out)
        .write_image(&[10, 20, 30, 40, 50, 60], 2, 1, ExtendedColorType::Rgb8)
        .unwrap();
    out
}

fn write(dir: &Path, bytes: &[u8]) -> std::path::PathBuf {
    let path = dir.join("a.png");
    std::fs::write(&path, bytes).unwrap();
    path
}

fn assert_refused(path: &Path, label: &str) {
    let refused = |result: Result<(), ImageError>| {
        let error = result.unwrap_err();
        assert!(
            matches!(error, ImageError::InvalidImage { .. }),
            "{label}: {error}"
        );
        assert!(
            error
                .to_string()
                .contains("damaged animation control chunk"),
            "{label}: {error}"
        );
    };
    refused(frame_count(path).map(drop));
    refused(decode_frame(path, 0).map(drop));
    refused(decode_frames(path, |_| true));
    refused(read_header_from_path(path).map(drop));
    refused(decode_from_path(path).map(drop));
}

fn damaged_files() -> Vec<(String, Vec<u8>)> {
    let apng = animation_fixtures::apng();
    let hidden = animation_fixtures::apng_with_hidden_default_image();
    let mut cases = Vec::new();
    for (name, base) in [
        ("default image is frame 0", &apng),
        ("hidden default image", &hidden),
    ] {
        for (field, offset) in [
            ("length", 0..4),
            ("type", 4..8),
            ("frames", 8..12),
            ("plays", 12..16),
            ("crc", 16..20),
        ] {
            for at in offset {
                cases.push((
                    format!("{name}: acTL {field} byte {at}"),
                    flipped(base, ACTL_AT + at),
                ));
            }
        }
        cases.push((format!("{name}: acTL removed"), without_actl(base)));
        cases.push((format!("{name}: too few declared"), resealed_actl(base, 2)));
        cases.push((format!("{name}: too many declared"), resealed_actl(base, 4)));
    }
    cases
}

#[test]
fn a_damaged_animation_control_chunk_is_refused_by_every_reader() {
    let dir = tempfile::tempdir().unwrap();
    for (label, bytes) in damaged_files() {
        assert_refused(&write(dir.path(), &bytes), &label);
    }
}

#[test]
fn an_intact_apng_still_opens_with_every_frame() {
    let dir = tempfile::tempdir().unwrap();
    for bytes in [
        animation_fixtures::apng(),
        animation_fixtures::apng_with_hidden_default_image(),
    ] {
        let path = write(dir.path(), &bytes);
        assert_eq!(frame_count(&path).unwrap(), 3);
        let mut seen = 0;
        decode_frames(&path, |frame| {
            frame.unwrap();
            seen += 1;
            true
        })
        .unwrap();
        assert_eq!(seen, 3);
    }
}

#[test]
fn a_png_without_animation_chunks_stays_a_single_frame() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), &plain_png());
    assert_eq!(frame_count(&path).unwrap(), 1);
    assert_eq!(decode_from_path(&path).unwrap().width(), 2);
}

#[test]
fn a_damaged_checksum_on_another_ancillary_chunk_is_still_ignored() {
    let dir = tempfile::tempdir().unwrap();
    let png = plain_png();
    let at = SIGNATURE_LEN + IHDR_CHUNK_LEN;
    let text = [
        &png[..at],
        &[
            0, 0, 0, 5, b't', b'E', b'X', b't', b'a', 0, b'b', b'c', b'd', 0, 0, 0, 0,
        ],
        &png[at..],
    ]
    .concat();
    let path = write(dir.path(), &text);
    assert_eq!(frame_count(&path).unwrap(), 1);
}

#[test]
fn a_lone_frame_chunk_without_an_animation_control_chunk_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let png = plain_png();
    for (kind, size) in [(b"fcTL", 26), (b"fdAT", 8)] {
        let with_chunk = [
            &png[..ACTL_AT],
            &chunk(kind, &vec![0; size]),
            &png[ACTL_AT..],
        ]
        .concat();
        assert_refused(&write(dir.path(), &with_chunk), &format!("{kind:?}"));
    }
}

#[test]
fn a_file_without_the_png_signature_is_not_blamed_on_its_animation_chunk() {
    let dir = tempfile::tempdir().unwrap();
    let both = flipped(&flipped(&animation_fixtures::apng(), 0), ACTL_AT + 16);
    let error = decode_from_path(&write(dir.path(), &both)).unwrap_err();
    assert!(!error.to_string().contains("animation control"), "{error}");
}
