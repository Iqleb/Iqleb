#[path = "support/icon_fixtures.rs"]
mod fixtures;

use fixtures::*;
use iqleb_image::{
    decode_frame, decode_frames, decode_from_path, frame_count, read_header_from_path, ImageError,
};

fn write(dir: &tempfile::TempDir, name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let path = dir.path().join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

fn error_of(name: &str, bytes: &[u8]) -> ImageError {
    let dir = tempfile::tempdir().unwrap();
    let path = write(&dir, name, bytes);
    decode_frame(&path, 0).unwrap_err()
}

fn damage_text(name: &str, bytes: &[u8]) -> String {
    match error_of(name, bytes) {
        ImageError::InvalidImage { source, .. } => iqleb_image::damaged_text("ICO", &source),
        other => panic!("expected a damaged-file error, got {other:?}"),
    }
}

fn valid_ico() -> Vec<u8> {
    ico(&[
        png(16, 16, &gradient(16, 16)),
        dib32(8, 8, &gradient(8, 8), None),
    ])
}

fn valid_icns() -> Vec<u8> {
    icns(&[
        (b"icp4", png(16, 16, &gradient(16, 16))),
        (b"is32", legacy_planes(&gradient(16, 16), &[])),
        (b"s8mk", alpha_plane(&gradient(16, 16))),
    ])
}

#[test]
fn an_ico_with_no_entries_or_a_foreign_header_is_refused() {
    assert_eq!(
        damage_text("none.ico", &[0, 0, 1, 0, 0, 0]),
        "it holds no images"
    );
    assert_eq!(
        damage_text("none.ico", &[9, 9, 9, 9, 1, 0]),
        "it doesn't start with an ICO header"
    );
    assert_eq!(
        damage_text("none.ico", &[0, 0, 1, 0, 1, 0, 0]),
        "the file is truncated or empty"
    );
}

#[test]
fn an_ico_entry_that_leaves_the_file_is_refused() {
    let mut bytes = valid_ico();
    let end = bytes.len() as u32 - 10;
    bytes[18..22].copy_from_slice(&end.to_le_bytes());
    assert_eq!(
        damage_text("outside.ico", &bytes),
        "image 1 lies outside the file or is empty"
    );
    let mut bytes = valid_ico();
    bytes[14..18].copy_from_slice(&0u32.to_le_bytes());
    assert_eq!(
        damage_text("empty.ico", &bytes),
        "image 1 lies outside the file or is empty"
    );
    let mut bytes = valid_ico();
    bytes[18..22].copy_from_slice(&5u32.to_le_bytes());
    assert_eq!(
        damage_text("overlap.ico", &bytes),
        "image 1 lies outside the file or is empty"
    );
}

#[test]
fn an_ico_claiming_more_entries_than_the_limit_is_refused_before_its_directory_is_read() {
    let mut bytes = vec![0, 0, 1, 0];
    bytes.extend(1025u16.to_le_bytes());
    assert!(matches!(
        error_of("many.ico", &bytes),
        ImageError::NeedsMemory { .. }
    ));
    let dir = tempfile::tempdir().unwrap();
    let path = write(&dir, "many.ico", &bytes);
    assert!(frame_count(&path).is_err());
    assert!(read_header_from_path(&path).is_err());
}

#[test]
fn an_icon_file_over_the_total_size_limit_is_refused_unread() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["huge.ico", "huge.icns"] {
        let path = dir.path().join(name);
        std::fs::File::create(&path)
            .unwrap()
            .set_len(257 * 1024 * 1024)
            .unwrap();
        assert!(matches!(
            decode_from_path(&path),
            Err(ImageError::NeedsMemory { .. })
        ));
    }
}

#[test]
fn a_dib_declaring_a_huge_canvas_is_refused_without_allocating_it() {
    let mut dib = dib32(2, 2, &gradient(2, 2), None);
    dib[4..8].copy_from_slice(&60_000u32.to_le_bytes());
    dib[8..12].copy_from_slice(&120_000u32.to_le_bytes());
    assert!(matches!(
        error_of("canvas.ico", &ico(&[dib])),
        ImageError::NeedsMemory { .. } | ImageError::AxisTooLarge { .. }
    ));
}

#[test]
fn a_png_entry_declaring_a_huge_canvas_is_refused() {
    let mut entry = png(2, 2, &gradient(2, 2));
    entry[16..20].copy_from_slice(&100_000u32.to_be_bytes());
    entry[20..24].copy_from_slice(&100_000u32.to_be_bytes());
    let error = error_of("canvas.ico", &ico(&[entry]));
    assert!(
        matches!(
            error,
            ImageError::NeedsMemory { .. } | ImageError::AxisTooLarge { .. }
        ),
        "{error:?}"
    );
}

#[test]
fn dib_variants_the_reader_cannot_decode_are_named() {
    let mut compressed = dib32(2, 2, &gradient(2, 2), None);
    compressed[16..20].copy_from_slice(&3u32.to_le_bytes());
    let mut sixteen = dib32(2, 2, &gradient(2, 2), None);
    sixteen[14..16].copy_from_slice(&16u16.to_le_bytes());
    let mut old_header = dib32(2, 2, &gradient(2, 2), None);
    old_header[0..4].copy_from_slice(&12u32.to_le_bytes());
    for (dib, wanted) in [
        (compressed, "compression type 3"),
        (sixteen, "16 bits per pixel"),
        (old_header, "a 12-byte bitmap header"),
    ] {
        match error_of("variant.ico", &ico(&[dib])) {
            ImageError::UnsupportedBmpVariant { variant, .. } => assert_eq!(variant, wanted),
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn a_dib_shorter_than_its_pixels_or_palette_or_header_is_refused() {
    let full = dib32(8, 8, &gradient(8, 8), None);
    assert_eq!(
        damage_text("short.ico", &ico(&[full[..30].to_vec()])),
        "an image is shorter than its bitmap header"
    );
    assert_eq!(
        damage_text("short.ico", &ico(&[full[..100].to_vec()])),
        "an image is shorter than its pixel data"
    );
    let mut palette = dib8(4, 4, &[[1, 2, 3]], |_, _| 0);
    palette[32..36].copy_from_slice(&200u32.to_le_bytes());
    palette.truncate(60);
    assert_eq!(
        damage_text("short.ico", &ico(&[palette])),
        "an image is shorter than its colour table"
    );
    let mut flat_width = dib32(2, 2, &gradient(2, 2), None);
    flat_width[4..8].copy_from_slice(&0u32.to_le_bytes());
    assert_eq!(
        damage_text("zero.ico", &ico(&[flat_width])),
        "an image declares a negative or zero width"
    );
}

#[test]
fn a_dib_with_no_mask_is_read_as_opaque() {
    let dir = tempfile::tempdir().unwrap();
    let samples = pixels(4, 4, |x, y| [x as u8, y as u8, 9, 255]);
    let mut dib = dib24(4, 4, &samples, Vec::new());
    dib.truncate(40 + 4 * 12);
    let path = write(&dir, "maskless.ico", &ico(&[dib]));
    assert_eq!(decode_frame(&path, 0).unwrap().to_rgba8().2, flat(&samples));
}

#[test]
fn a_damaged_png_entry_is_a_damaged_icon_not_a_crash() {
    let mut entry = png(16, 16, &gradient(16, 16));
    let at = entry.len() / 2;
    entry.truncate(at);
    assert_eq!(
        damage_text("cut.ico", &ico(&[entry])),
        "the file is truncated or empty"
    );
}

#[test]
fn every_truncation_of_a_valid_icon_fails_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    for (name, bytes) in [("cut.ico", valid_ico()), ("cut.icns", valid_icns())] {
        for length in 0..bytes.len() {
            let path = write(&dir, name, &bytes[..length]);
            assert!(frame_count(&path).is_err(), "{name} {length}");
            assert!(decode_from_path(&path).is_err(), "{name} {length}");
            assert!(read_header_from_path(&path).is_err(), "{name} {length}");
            assert!(decode_frames(&path, |_| true).is_err(), "{name} {length}");
        }
    }
}

#[test]
fn an_icns_longer_than_the_file_is_truncated_and_a_short_chunk_is_refused() {
    let mut bytes = valid_icns();
    let declared = bytes.len() as u32 + 100;
    bytes[4..8].copy_from_slice(&declared.to_be_bytes());
    assert_eq!(
        damage_text("cut.icns", &bytes),
        "the file is truncated or empty"
    );
    let mut bytes = valid_icns();
    bytes[12..16].copy_from_slice(&4u32.to_be_bytes());
    assert!(damage_text("short.icns", &bytes).contains("runs past the end of the file"));
    let mut bytes = valid_icns();
    bytes[12..16].copy_from_slice(&u32::MAX.to_be_bytes());
    assert!(damage_text("long.icns", &bytes).contains("runs past the end of the file"));
    assert_eq!(
        damage_text("tiny.icns", b"icns\0\0\0\x04"),
        "its declared length is shorter than its header"
    );
}

#[test]
fn an_icns_with_no_image_it_reads_is_refused_by_name() {
    assert_eq!(
        damage_text(
            "none.icns",
            &icns(&[(b"TOC ", vec![0; 8]), (b"icnV", vec![0; 4])])
        ),
        "it holds no image Iqleb reads"
    );
    assert_eq!(
        damage_text("none.icns", &icns(&[(b"ics8", vec![0; 8])])),
        "it holds no image Iqleb reads"
    );
}

#[test]
fn an_icns_with_more_sections_than_the_limit_is_refused() {
    let chunks: Vec<(&[u8; 4], Vec<u8>)> = std::iter::repeat_n((b"name", vec![0]), 1025).collect();
    assert!(matches!(
        error_of("many.icns", &icns(&chunks)),
        ImageError::NeedsMemory { .. }
    ));
}

#[test]
fn an_unreadable_icns_entry_fails_alone_and_its_neighbours_still_decode() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(
        &dir,
        "mixed.icns",
        &icns(&[
            (b"ic04", vec![b'A', b'R', b'G', b'B', 1, 2, 3]),
            (b"icp4", png(16, 16, &gradient(16, 16))),
            (
                b"ic08",
                vec![0, 0, 0, 12, b'j', b'P', b' ', b' ', 13, 10, 135, 10],
            ),
            (b"icp5", png(32, 32, &gradient(32, 32))),
        ]),
    );
    assert_eq!(frame_count(&path).unwrap(), 4);
    let mut outcomes = Vec::new();
    decode_frames(&path, |frame| {
        outcomes.push(frame.map_err(|error| {
            iqleb_image::decode_failure_text(&match error {
                ImageError::InvalidImage { source, .. } => source,
                other => panic!("{other:?}"),
            })
        }));
        true
    })
    .unwrap();
    assert!(
        outcomes[0].is_err() && outcomes[1].is_ok() && outcomes[2].is_err() && outcomes[3].is_ok()
    );
    assert_eq!(decode_frame(&path, 3).unwrap().width(), 32);
}

#[test]
fn damaged_legacy_icns_data_is_refused() {
    let samples = gradient(16, 16);
    let mut packed = legacy_planes(&samples, &[]);
    packed.truncate(packed.len() - 20);
    assert!(matches!(
        error_of("cut.icns", &icns(&[(b"is32", packed)])),
        ImageError::InvalidImage { .. }
    ));
    let wrong_mask = icns(&[
        (b"is32", legacy_planes(&samples, &[])),
        (b"s8mk", vec![255; 10]),
    ]);
    assert_eq!(
        damage_text("mask.icns", &wrong_mask),
        "an image's transparency mask has the wrong size"
    );
    let run_past_the_plane = icns(&[(b"is32", vec![0xff, 7, 0xff, 7, 0xff, 7])]);
    assert!(matches!(
        error_of("run.icns", &run_past_the_plane),
        ImageError::InvalidImage { .. }
    ));
}

#[test]
fn an_icon_renamed_to_another_extension_names_what_it_holds() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(&dir, "renamed.png", &valid_ico());
    assert!(matches!(
        decode_from_path(&path),
        Err(ImageError::WrongExtension {
            actual: "ICO",
            extension: "ico",
            ..
        })
    ));
    let path = write(&dir, "renamed.jpg", &valid_icns());
    assert!(matches!(
        decode_from_path(&path),
        Err(ImageError::WrongExtension {
            actual: "ICNS",
            extension: "icns",
            ..
        })
    ));
    let path = write(&dir, "real.icns", &valid_ico());
    assert!(matches!(
        decode_from_path(&path),
        Err(ImageError::WrongExtension { actual: "ICO", .. })
    ));
}

#[test]
fn a_cursor_file_is_not_read_as_an_icon() {
    let mut cursor = valid_ico();
    cursor[2] = 2;
    let dir = tempfile::tempdir().unwrap();
    let path = write(&dir, "pointer.ico", &cursor);
    assert!(decode_from_path(&path).is_err());
}
