#[path = "support/raw_builder.rs"]
#[allow(dead_code)]
mod raw_builder;

use std::fs::OpenOptions;

use iqleb_image::{
    decode_from_path, read_header_from_path, ImageError, MAX_RAW_INPUT_BYTES, MAX_RAW_PREVIEW_BYTES,
};
use raw_builder::{jpeg, write, Raw, Tiff};

const ADVICE: &str = "export a JPEG or TIFF from your RAW tool";

fn error_of(name: &str, bytes: &[u8]) -> ImageError {
    let dir = tempfile::tempdir().unwrap();
    decode_from_path(&write(&dir, name, bytes)).unwrap_err()
}

fn unsupported_bytes(name: &str, bytes: &[u8]) -> String {
    match error_of(name, bytes) {
        ImageError::UnsupportedRaw { reason, .. } => reason,
        other => panic!("expected UnsupportedRaw, got {other:?}"),
    }
}

fn unsupported(raw: &Raw) -> String {
    unsupported_bytes("photo.nef", &raw.bytes())
}

fn damaged(name: &str, bytes: &[u8]) -> String {
    match error_of(name, bytes) {
        ImageError::InvalidRaw { reason, .. } => reason,
        other => panic!("expected InvalidRaw, got {other:?}"),
    }
}

#[test]
fn a_preview_smaller_than_the_picture_is_refused_by_model_and_sizes() {
    let raw = Raw {
        exif_size: Some((6000, 4000)),
        ..Raw::new(vec![jpeg(160, 120, 1), jpeg(1616, 1080, 2)])
    };
    let reason = unsupported(&raw);
    assert!(
        reason.starts_with(
            "the Acme X1 stores a 1616 \u{d7} 1080 preview of a 6000 \u{d7} 4000 picture"
        ),
        "{reason}"
    );
    assert!(reason.contains("silently resize"));
    assert!(reason.ends_with(ADVICE));
}

#[test]
fn a_file_without_any_preview_is_refused_by_model() {
    let raw = Raw {
        sensor: Some((6000, 4000)),
        ..Raw::new(vec![])
    };
    assert_eq!(
        unsupported(&raw),
        format!("the Acme X1 carries no embedded JPEG preview; {ADVICE}")
    );
}

#[test]
fn a_preview_with_no_recorded_picture_size_is_refused_rather_than_guessed() {
    let reason = unsupported(&Raw::new(vec![jpeg(64, 48, 1)]));
    assert!(
        reason.contains("doesn't record its picture size"),
        "{reason}"
    );
}

#[test]
fn nikon_high_efficiency_data_is_refused_by_name_even_with_a_full_size_preview() {
    let raw = Raw {
        make: "NIKON CORPORATION",
        model: "NIKON Z 9",
        sensor: Some((64, 48)),
        tico: true,
        ..Raw::new(vec![jpeg(64, 48, 1)])
    };
    let reason = unsupported(&raw);
    assert!(
        reason.starts_with("the NIKON Z 9 stores its sensor data as Nikon High Efficiency NEF"),
        "{reason}"
    );
    assert!(reason.ends_with(ADVICE));
}

#[test]
fn the_model_falls_back_to_the_make_and_then_to_the_extension() {
    let reduced = |make, model| Raw {
        make,
        model,
        exif_size: Some((6000, 4000)),
        ..Raw::new(vec![jpeg(16, 16, 1)])
    };
    assert!(unsupported(&reduced("Acme", "")).starts_with("the Acme stores"));
    assert!(unsupported(&reduced("", "")).starts_with("the NEF file stores"));
}

#[test]
fn a_file_that_is_not_a_tiff_is_refused_as_damaged() {
    assert_eq!(
        damaged("photo.dng", &jpeg(8, 8, 1)),
        "it doesn't start with a TIFF header"
    );
    assert_eq!(
        damaged("photo.dng", b"II*"),
        "it is too short to hold a TIFF header"
    );
    let mut bytes = Tiff::new(false).bytes;
    bytes[4] = 4;
    assert_eq!(
        damaged("photo.dng", &bytes),
        "its first directory starts inside the header"
    );
}

#[test]
fn a_directory_past_the_end_of_the_file_is_refused() {
    let mut tiff = Tiff::new(false);
    tiff.first(100_000);
    assert_eq!(
        damaged("photo.dng", &tiff.bytes),
        "a directory runs past the end of the file"
    );
}

#[test]
fn a_directory_that_chains_back_to_itself_is_refused() {
    let mut tiff = Tiff::new(false);
    let at = tiff.reserve(0);
    tiff.fill(at, &[], at);
    tiff.first(at);
    assert_eq!(
        damaged("photo.dng", &tiff.bytes),
        "its directories loop back on themselves"
    );
}

#[test]
fn a_sub_directory_that_points_at_its_parent_is_refused() {
    let mut tiff = Tiff::new(false);
    let at = tiff.reserve(1);
    let entry = tiff.long(330, at);
    tiff.fill(at, &[entry], 0);
    tiff.first(at);
    assert_eq!(
        damaged("photo.dng", &tiff.bytes),
        "its directories loop back on themselves"
    );
}

#[test]
fn a_long_chain_of_directories_is_refused_after_thirty_two() {
    let mut tiff = Tiff::new(false);
    let mut next = 0;
    for _ in 0..33 {
        next = tiff.directory(&[], next);
    }
    tiff.first(next);
    assert_eq!(
        damaged("photo.dng", &tiff.bytes),
        "it has more than 32 directories"
    );
}

#[test]
fn directories_nested_deeper_than_three_levels_are_not_followed() {
    let preview = jpeg(32, 24, 1);
    let mut tiff = Tiff::new(false);
    let at = tiff.append(&preview);
    let leaf_entries = [tiff.long(513, at), tiff.long(514, preview.len() as u32)];
    let mut inner = tiff.directory(&leaf_entries, 0);
    for _ in 0..4 {
        let entry = tiff.long(330, inner);
        inner = tiff.directory(&[entry], 0);
    }
    tiff.first(inner);
    let reason = unsupported_bytes("photo.dng", &tiff.bytes);
    assert!(reason.contains("no embedded JPEG preview"), "{reason}");
}

#[test]
fn a_directory_that_declares_too_many_entries_is_refused_before_it_is_read() {
    let mut tiff = Tiff::new(false);
    let at = tiff.append(&[0; 8]);
    tiff.bytes[at as usize..at as usize + 2].copy_from_slice(&5000u16.to_le_bytes());
    tiff.first(at);
    assert_eq!(
        damaged("photo.dng", &tiff.bytes),
        "its directories hold too many entries"
    );
}

#[test]
fn a_preview_that_starts_outside_the_file_is_refused() {
    let mut tiff = Tiff::new(false);
    let entries = [tiff.long(513, 9_000_000), tiff.long(514, 1000)];
    let first = tiff.directory(&entries, 0);
    tiff.first(first);
    assert_eq!(
        damaged("photo.dng", &tiff.bytes),
        "a preview runs past the end of the file"
    );
}

#[test]
fn a_preview_that_ends_past_the_file_is_refused_even_when_its_start_is_inside() {
    let preview = jpeg(32, 24, 1);
    let mut tiff = Tiff::new(false);
    let at = tiff.append(&preview);
    let entries = [
        tiff.long(513, at),
        tiff.long(514, preview.len() as u32 + 1000),
    ];
    let first = tiff.directory(&entries, 0);
    tiff.first(first);
    assert_eq!(
        damaged("photo.dng", &tiff.bytes),
        "a preview runs past the end of the file"
    );
}

#[test]
fn an_offset_and_length_that_overflow_are_refused_without_a_panic() {
    let mut tiff = Tiff::new(false);
    let entries = [tiff.long(513, u32::MAX), tiff.long(514, u32::MAX)];
    let first = tiff.directory(&entries, 0);
    tiff.first(first);
    assert_eq!(
        damaged("photo.dng", &tiff.bytes),
        "a preview runs past the end of the file"
    );
}

#[test]
fn a_candidate_that_is_not_a_jpeg_is_ignored() {
    let mut tiff = Tiff::new(false);
    let at = tiff.append(&[0x42; 64]);
    let entries = [tiff.long(513, at), tiff.long(514, 64)];
    let first = tiff.directory(&entries, 0);
    tiff.first(first);
    let reason = unsupported_bytes("photo.dng", &tiff.bytes);
    assert!(reason.contains("no embedded JPEG preview"), "{reason}");
}

fn sparse(len: u64, head: &[u8]) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = write(&dir, "photo.dng", head);
    OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_len(len)
        .unwrap();
    (dir, path)
}

#[test]
fn a_file_above_the_input_ceiling_is_refused_before_anything_is_read() {
    let (_dir, path) = sparse(MAX_RAW_INPUT_BYTES + 1, b"II*\0\x08\0\0\0");
    match decode_from_path(&path).unwrap_err() {
        ImageError::UnsupportedRaw { reason, .. } => assert!(
            reason.contains("above the 1073741824 byte limit"),
            "{reason}"
        ),
        other => panic!("{other:?}"),
    }
    assert!(read_header_from_path(&path).is_err());
}

#[test]
fn a_preview_above_the_preview_ceiling_is_refused_before_it_is_allocated() {
    let preview = jpeg(32, 24, 1);
    let mut tiff = Tiff::new(false);
    let at = tiff.append(&preview);
    let length = MAX_RAW_PREVIEW_BYTES as u32 + 1;
    let exif_entries = [tiff.long(0xA002, 32), tiff.long(0xA003, 24)];
    let exif_at = tiff.directory(&exif_entries, 0);
    let entries = [
        tiff.long(513, at),
        tiff.long(514, length),
        tiff.long(34665, exif_at),
    ];
    let first = tiff.directory(&entries, 0);
    tiff.first(first);
    let total = u64::from(at) + u64::from(length);
    let (_dir, path) = sparse(total.max(tiff.bytes.len() as u64), &tiff.bytes);
    match decode_from_path(&path).unwrap_err() {
        ImageError::UnsupportedRaw { reason, .. } => {
            assert!(reason.contains("byte limit"), "{reason}")
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_truncated_container_is_refused_not_misread() {
    let bytes = Raw {
        sensor: Some((32, 24)),
        ..Raw::new(vec![jpeg(32, 24, 1)])
    }
    .bytes();
    for cut in [10, 40, bytes.len() / 2, bytes.len() - 5] {
        assert!(decode_from_path(&write(
            &tempfile::tempdir().unwrap(),
            "photo.dng",
            &bytes[..cut]
        ))
        .is_err());
    }
}

#[test]
fn the_message_carries_the_path_and_ends_with_a_full_stop() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(&dir, "photo.nef", &Raw::new(vec![jpeg(8, 8, 1)]).bytes());
    let text = decode_from_path(&path).unwrap_err().to_string();
    assert!(text.starts_with(&format!(
        "'{}' can't be read as a camera RAW picture: ",
        path.display()
    )));
    assert!(text.ends_with("RAW tool."));
}
