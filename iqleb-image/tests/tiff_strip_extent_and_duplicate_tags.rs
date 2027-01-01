#[path = "support/tiff_fixtures.rs"]
#[allow(dead_code)]
mod tiff_fixtures;

use std::path::{Path, PathBuf};

use iqleb_image::{
    decode_failure_text, decode_frame, decode_frames, decode_from_path, encode_to_memory,
    frame_count, DecodedImage, EncodeFormat, ImageError, ImageOptions,
};

const TRUNCATED: &str = "the file is truncated or empty";
const SIDE: u32 = 24;

fn picture() -> DecodedImage {
    let pixels = (0..SIDE * SIDE)
        .flat_map(|index| {
            let (x, y) = (index % SIDE, index / SIDE);
            [(x * 10) as u8, (y * 10) as u8, ((x * y) % 251) as u8, 255]
        })
        .collect();
    DecodedImage::from_rgba8(SIDE, SIDE, pixels).unwrap()
}

fn jpeg_page() -> tiff_fixtures::Page {
    let jpeg = encode_to_memory(EncodeFormat::Jpeg, &picture(), ImageOptions::default()).unwrap();
    tiff_fixtures::Page::new(
        SIDE,
        SIDE,
        jpeg,
        &[(258, &[8, 8, 8]), (259, &[7]), (262, &[6]), (277, &[3])],
    )
}

fn rgb_page(shade: u8) -> tiff_fixtures::Page {
    tiff_fixtures::Page::new(
        4,
        2,
        vec![shade; 24],
        &[(258, &[8, 8, 8]), (262, &[2]), (277, &[3])],
    )
}

fn write(bytes: &[u8]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("page.tif");
    std::fs::write(&path, bytes).unwrap();
    (dir, path)
}

fn text(error: &ImageError) -> String {
    match error {
        ImageError::InvalidImage { source, .. } | ImageError::InvalidImageData { source, .. } => {
            decode_failure_text(source)
        }
        other => other.to_string(),
    }
}

fn assert_truncated(path: &Path) {
    let error = decode_from_path(path).expect_err("refused");
    assert!(text(&error).contains(TRUNCATED), "{error}");
    let error = decode_frame(path, 0).expect_err("refused");
    assert!(text(&error).contains(TRUNCATED), "{error}");
}

fn entry_at(bytes: &[u8], ifd: usize, tag: u16) -> usize {
    let count = u16::from_le_bytes([bytes[ifd], bytes[ifd + 1]]) as usize;
    (0..count)
        .map(|index| ifd + 2 + index * 12)
        .find(|at| u16::from_le_bytes([bytes[*at], bytes[*at + 1]]) == tag)
        .unwrap()
}

fn first_samples(path: &Path) -> Vec<Result<u8, ImageError>> {
    let mut results = Vec::new();
    decode_frames(path, |page| {
        results.push(page.map(|image| image.to_rgba8().2[0]));
        true
    })
    .unwrap();
    results
}

fn rename_tag(bytes: &mut [u8], ifd: usize, from: u16, to: u16) {
    let entry = entry_at(bytes, ifd, from);
    bytes[entry..entry + 2].copy_from_slice(&to.to_le_bytes());
}

#[test]
fn a_jpeg_tiff_cut_inside_its_strip_is_refused_as_truncated() {
    let whole = tiff_fixtures::build(&[jpeg_page()]).0;
    let (_dir, path) = write(&whole);
    decode_from_path(&path).unwrap();
    for removed in [1, 2, 3, 40, whole.len() / 4] {
        let (_dir, path) = write(&whole[..whole.len() - removed]);
        assert_truncated(&path);
    }
}

#[test]
fn a_duplicate_image_width_tag_is_refused_naming_the_tag() {
    let (mut bytes, offsets) = tiff_fixtures::build(&[rgb_page(9)]);
    rename_tag(&mut bytes, offsets[0] as usize, 278, 256);
    let (_dir, path) = write(&bytes);
    let error = decode_from_path(&path).expect_err("refused").to_string();
    assert!(error.contains("isn't a valid TIFF"), "{error}");
    assert!(
        error.contains("its directory lists tag 256 twice"),
        "{error}"
    );
}

#[test]
fn only_the_page_with_a_duplicate_tag_is_refused_under_page_all() {
    let (mut bytes, offsets) = tiff_fixtures::build(&[rgb_page(1), rgb_page(2), rgb_page(3)]);
    rename_tag(&mut bytes, offsets[1] as usize, 278, 256);
    let (_dir, path) = write(&bytes);
    let results = first_samples(&path);
    assert_eq!(frame_count(&path).unwrap(), 3);
    assert_eq!(results.len(), 3);
    assert_eq!(results[0].as_ref().unwrap(), &1);
    assert!(results[1]
        .as_ref()
        .unwrap_err()
        .to_string()
        .contains("its directory lists tag 256 twice"));
    assert_eq!(results[2].as_ref().unwrap(), &3);
}

fn set_long(bytes: &mut [u8], ifd: usize, tag: u16, value: u32) {
    let entry = entry_at(bytes, ifd, tag);
    bytes[entry + 8..entry + 12].copy_from_slice(&value.to_le_bytes());
}

fn ordered(value: u64, width: usize, big_endian: bool) -> Vec<u8> {
    let bytes = value.to_le_bytes();
    let mut bytes = bytes[..width].to_vec();
    if big_endian {
        bytes.reverse();
    }
    bytes
}

fn flavoured_tiff(bigtiff: bool, big_endian: bool, tags: &[u16], directory_count: u64) -> Vec<u8> {
    let field = if bigtiff { 8 } else { 4 };
    let entry_size = if bigtiff { 20 } else { 12 };
    let count_size = if bigtiff { 8 } else { 2 };
    let first_ifd: u64 = if bigtiff { 16 } else { 8 };
    let pixels_at = first_ifd + count_size as u64 + (tags.len() * entry_size) as u64 + field as u64;
    let mut out = Vec::new();
    out.extend(if big_endian { b"MM" } else { b"II" });
    out.extend(ordered(if bigtiff { 43 } else { 42 }, 2, big_endian));
    if bigtiff {
        out.extend(ordered(8, 2, big_endian));
        out.extend(ordered(0, 2, big_endian));
    }
    out.extend(ordered(first_ifd, field, big_endian));
    out.extend(ordered(directory_count, count_size, big_endian));
    for tag in tags {
        let (kind, value) = match tag {
            256 => (4, 2),
            257 | 278 => (4, 1),
            258 | 277 => (3, if *tag == 258 { 8 } else { 1 }),
            262 => (3, 1),
            273 => (4, pixels_at),
            279 => (4, 2),
            other => panic!("unexpected tag {other}"),
        };
        out.extend(ordered(u64::from(*tag), 2, big_endian));
        out.extend(ordered(kind, 2, big_endian));
        out.extend(ordered(1, field, big_endian));
        let mut inline = ordered(value, if kind == 3 { 2 } else { 4 }, big_endian);
        inline.resize(field, 0);
        out.extend(inline);
    }
    out.extend(ordered(0, field, big_endian));
    out.extend([7, 9]);
    out
}

const SORTED_TAGS: [u16; 8] = [256, 257, 258, 262, 273, 277, 278, 279];
const DUPLICATED_TAGS: [u16; 8] = [256, 257, 258, 262, 273, 277, 256, 279];
const LAST_DUPLICATED_TAGS: [u16; 8] = [256, 257, 258, 262, 273, 277, 278, 256];

#[test]
fn a_duplicate_tag_is_refused_in_every_byte_order_and_tiff_flavour() {
    for bigtiff in [false, true] {
        for big_endian in [false, true] {
            let mut valid = flavoured_tiff(bigtiff, big_endian, &SORTED_TAGS, 8);
            valid.extend([0; 1000]);
            let (_dir, path) = write(&valid);
            let image = decode_from_path(&path).unwrap();
            assert_eq!(image.to_rgba8().2[0], 7, "{bigtiff} {big_endian}");

            for tags in [&DUPLICATED_TAGS, &LAST_DUPLICATED_TAGS] {
                let duplicated = flavoured_tiff(bigtiff, big_endian, tags, 8);
                let (_dir, path) = write(&duplicated);
                let error = decode_from_path(&path).expect_err("refused").to_string();
                assert!(error.contains("tag 256"), "{bigtiff} {big_endian}: {error}");
            }
        }
    }
}

#[test]
fn a_directory_declaring_an_enormous_entry_count_is_refused_without_allocating() {
    for big_endian in [false, true] {
        let bytes = flavoured_tiff(true, big_endian, &SORTED_TAGS, 1 << 40);
        let (_dir, path) = write(&bytes);
        assert!(decode_from_path(&path).is_err());
        assert!(decode_frame(&path, 0).is_err());
    }
}

#[test]
fn a_duplicate_tag_on_the_first_page_leaves_the_later_pages_readable() {
    let (mut bytes, offsets) = tiff_fixtures::build(&[rgb_page(1), rgb_page(2), rgb_page(3)]);
    rename_tag(&mut bytes, offsets[0] as usize, 278, 256);
    let (_dir, path) = write(&bytes);
    let results = first_samples(&path);
    assert!(results[0]
        .as_ref()
        .expect_err("refused")
        .to_string()
        .contains("tag 256"));
    assert_eq!(results[1].as_ref().unwrap(), &2);
    assert_eq!(results[2].as_ref().unwrap(), &3);
}

#[test]
fn only_the_cut_jpeg_page_is_refused_under_page_all() {
    let whole = tiff_fixtures::build(&[jpeg_page(), jpeg_page()]).0;
    let (_dir, path) = write(&whole[..whole.len() - 40]);
    let results = first_samples(&path);
    assert!(results[0].is_ok());
    let error = results[1].as_ref().expect_err("refused");
    assert!(text(error).contains(TRUNCATED), "{error}");
}

#[test]
fn an_uncompressed_strip_declared_past_the_end_but_fully_present_still_converts() {
    let (mut bytes, offsets) = tiff_fixtures::build(&[rgb_page(5)]);
    set_long(&mut bytes, offsets[0] as usize, 279, 24 + 100);
    let (_dir, path) = write(&bytes);
    let image = decode_from_path(&path).unwrap();
    assert_eq!(image.to_rgba8().2[0], 5);
}

fn multi_strip_jpeg_tiff() -> (Vec<u8>, Vec<usize>) {
    let strips: Vec<Vec<u8>> = (0..3)
        .map(|strip| {
            let pixels = vec![(strip * 80) as u8; (SIDE * 8 * 4) as usize];
            let image = DecodedImage::from_rgba8(SIDE, 8, pixels).unwrap();
            encode_to_memory(EncodeFormat::Jpeg, &image, ImageOptions::default()).unwrap()
        })
        .collect();
    let count = strips.len() as u32;
    let spill = 8 + 2 + 9 * 12 + 4;
    let first = spill + 6 + 8 * count;
    let mut starts = Vec::new();
    let mut next = first;
    for strip in &strips {
        starts.push(next);
        next += strip.len() as u32;
    }
    let entries: [(u16, u16, u32, u32); 9] = [
        (256, 4, 1, SIDE),
        (257, 4, 1, SIDE),
        (258, 3, 3, spill),
        (259, 3, 1, 7),
        (262, 3, 1, 6),
        (273, 4, count, spill + 6),
        (277, 3, 1, 3),
        (278, 4, 1, 8),
        (279, 4, count, spill + 6 + 4 * count),
    ];
    let mut bytes = b"II\x2a\0\x08\0\0\0".to_vec();
    bytes.extend((entries.len() as u16).to_le_bytes());
    for (tag, kind, number, value) in entries {
        bytes.extend(tag.to_le_bytes());
        bytes.extend(kind.to_le_bytes());
        bytes.extend(number.to_le_bytes());
        if kind == 3 && number == 1 {
            bytes.extend((value as u16).to_le_bytes());
            bytes.extend([0, 0]);
        } else {
            bytes.extend(value.to_le_bytes());
        }
    }
    bytes.extend(0u32.to_le_bytes());
    bytes.extend([8, 0, 8, 0, 8, 0]);
    bytes.extend(starts.iter().flat_map(|start| start.to_le_bytes()));
    bytes.extend(
        strips
            .iter()
            .flat_map(|strip| (strip.len() as u32).to_le_bytes()),
    );
    for strip in &strips {
        bytes.extend(strip);
    }
    (bytes, strips.iter().map(Vec::len).collect())
}

#[test]
fn a_multi_strip_jpeg_tiff_cut_inside_a_later_strip_is_refused_as_truncated() {
    let (whole, lengths) = multi_strip_jpeg_tiff();
    let (_dir, path) = write(&whole);
    assert_eq!(decode_from_path(&path).unwrap().to_rgba8().1, SIDE);
    for removed in [
        1,
        lengths[2] / 2,
        lengths[2] + 1,
        lengths[2] + lengths[1] / 2,
    ] {
        let (_dir, path) = write(&whole[..whole.len() - removed]);
        assert_truncated(&path);
    }
}
