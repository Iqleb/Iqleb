#[path = "support/raw_builder.rs"]
#[allow(dead_code)]
mod raw_builder;

use iqleb_image::{decode_from_memory, decode_from_path, ImageError};
use raw_builder::{bx, canon_meta, jpeg, write, Cr3};

fn cr3(tracks: Vec<(u16, u16, Vec<u8>)>, size: Option<(u32, u32)>) -> Cr3 {
    Cr3 {
        brand: b"crx ",
        meta: canon_meta("Canon", "Canon EOS R5", 1, size),
        tracks,
    }
}

fn error_of(bytes: &[u8]) -> ImageError {
    let dir = tempfile::tempdir().unwrap();
    decode_from_path(&write(&dir, "photo.cr3", bytes)).unwrap_err()
}

fn unsupported(bytes: &[u8]) -> String {
    match error_of(bytes) {
        ImageError::UnsupportedRaw { reason, .. } => reason,
        other => panic!("expected UnsupportedRaw, got {other:?}"),
    }
}

fn damaged(bytes: &[u8]) -> String {
    match error_of(bytes) {
        ImageError::InvalidRaw { reason, .. } => reason,
        other => panic!("expected InvalidRaw, got {other:?}"),
    }
}

#[test]
fn the_full_size_jpeg_track_is_the_preview() {
    let preview = jpeg(64, 48, 3);
    let file = cr3(
        vec![
            (64, 48, preview.clone()),
            (16, 12, jpeg(16, 12, 4)),
            (66, 50, vec![7; 40]),
        ],
        Some((64, 48)),
    );
    let dir = tempfile::tempdir().unwrap();
    let image = decode_from_path(&write(&dir, "photo.cr3", &file.bytes())).unwrap();
    assert_eq!(
        image.to_rgba8(),
        decode_from_memory(&preview).unwrap().to_rgba8()
    );
    assert!(image.raw_preview().is_some());
}

#[test]
fn the_picture_size_falls_back_to_the_largest_track_when_the_exif_box_is_missing() {
    let file = cr3(vec![(64, 48, jpeg(64, 48, 3)), (64, 48, vec![7; 40])], None);
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        decode_from_path(&write(&dir, "photo.cr3", &file.bytes()))
            .unwrap()
            .width(),
        64
    );
}

#[test]
fn a_reduced_preview_is_refused_by_the_model_in_the_identity_box() {
    let file = cr3(vec![(16, 12, jpeg(16, 12, 3))], Some((6720, 4480)));
    let reason = unsupported(&file.bytes());
    assert!(
        reason.starts_with(
            "the Canon EOS R5 stores a 16 \u{d7} 12 preview of a 6720 \u{d7} 4480 picture"
        ),
        "{reason}"
    );
}

#[test]
fn a_file_whose_tracks_hold_no_jpeg_is_refused_by_name() {
    let file = cr3(vec![(6720, 4480, vec![9; 64])], Some((6720, 4480)));
    assert_eq!(
        unsupported(&file.bytes()),
        "the Canon EOS R5 carries no embedded JPEG preview; export a JPEG or TIFF from your RAW tool"
    );
}

#[test]
fn another_brand_is_refused_as_not_a_cr3() {
    let mut file = cr3(vec![(64, 48, jpeg(64, 48, 3))], Some((64, 48)));
    file.brand = b"heic";
    assert_eq!(damaged(&file.bytes()), "it isn't a Canon CR3 file");
    assert_eq!(
        damaged(&jpeg(8, 8, 1)),
        "a box runs past the end of what holds it"
    );
}

#[test]
fn a_box_that_runs_past_its_parent_is_refused() {
    let mut bytes = cr3(vec![(64, 48, jpeg(64, 48, 3))], Some((64, 48))).bytes();
    let ftyp_len = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
    bytes[ftyp_len + 3] += 200;
    assert_eq!(damaged(&bytes), "a box runs past the end of what holds it");
}

#[test]
fn a_file_with_no_movie_box_is_refused() {
    let ftyp = bx(b"ftyp", b"crx \0\0\0\x01crx isom");
    assert_eq!(damaged(&ftyp), "it has no movie box");
}

#[test]
fn more_than_two_hundred_fifty_six_boxes_are_refused() {
    let mut bytes = bx(b"ftyp", b"crx \0\0\0\x01crx isom");
    for _ in 0..300 {
        bytes.extend(bx(b"free", &[]));
    }
    assert_eq!(damaged(&bytes), "it has more than 256 boxes");
}

#[test]
fn a_track_whose_sample_lies_outside_the_file_is_refused() {
    let mut file = cr3(vec![(64, 48, jpeg(64, 48, 3))], Some((64, 48))).bytes();
    let at = file
        .windows(4)
        .position(|window| window == b"co64")
        .unwrap()
        + 4
        + 4
        + 4;
    file[at..at + 8].copy_from_slice(&u64::MAX.to_be_bytes());
    assert_eq!(damaged(&file), "a preview runs past the end of the file");
}

#[test]
fn boxes_nested_too_deeply_are_refused() {
    let mut inner = bx(b"free", &[]);
    for _ in 0..10 {
        inner = bx(b"mdia", &inner);
    }
    let trak = bx(b"trak", &inner);
    let mut bytes = bx(b"ftyp", b"crx \0\0\0\x01crx isom");
    bytes.extend(bx(b"moov", &trak));
    assert_eq!(damaged(&bytes), "its boxes nest too deeply");
}

#[test]
fn a_box_declaring_the_largest_wide_length_is_refused_as_damaged() {
    let mut bytes = bx(
        b"ftyp",
        &[b"crx ".as_slice(), &[0, 0, 0, 1], b"crx ".as_slice()].concat(),
    );
    bytes.extend_from_slice(&[0, 0, 0, 1]);
    bytes.extend_from_slice(b"moov");
    bytes.extend_from_slice(&[0xFF; 8]);
    assert_eq!(damaged(&bytes), "a box runs past the end of what holds it");
}
