#[path = "support/lossless_jpeg_fixtures.rs"]
#[allow(dead_code)]
mod lossless_jpeg_fixtures;

#[path = "support/tiff_fixtures.rs"]
#[allow(dead_code)]
mod tiff_fixtures;

#[path = "support/multi_scan_fixtures.rs"]
#[allow(dead_code)]
mod multi_scan_fixtures;

use iqleb_image::{
    decode_frames, decode_from_memory, decode_from_path, inspect_summary, read_summary_from_path,
    ImageError,
};
use lossless_jpeg_fixtures::chunked_tiff;
use multi_scan_fixtures::{colour, grey, marker_at};
use tiff_fixtures::Page;

fn with_frame(mut jpeg: Vec<u8>, marker: u8) -> Vec<u8> {
    let sof = marker_at(&jpeg, 0xc0);
    jpeg[sof + 1] = marker;
    jpeg
}

fn rgb_page(jpeg: Vec<u8>) -> Page {
    Page::new(
        16,
        16,
        jpeg,
        &[(258, &[8, 8, 8]), (259, &[7]), (262, &[6]), (277, &[3])],
    )
}

fn grey_page(jpeg: Vec<u8>) -> Page {
    Page::new(
        16,
        16,
        jpeg,
        &[(258, &[8]), (259, &[7]), (262, &[1]), (277, &[1])],
    )
}

fn written(bytes: &[u8]) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("scan.tif");
    std::fs::write(&path, bytes).unwrap();
    (dir, path)
}

fn named(error: &ImageError, page: usize, variant: &str) {
    let text = error.to_string();
    let expected = format!("page {page} uses a TIFF variant Iqleb can't read ({variant}).");
    assert!(text.contains(&expected), "{text}");
    assert!(!text.contains("damaged"), "{text}");
}

fn refusals(bytes: &[u8], page: usize, variant: &str) {
    let (_dir, path) = written(bytes);
    named(&decode_from_path(&path).unwrap_err(), page, variant);
    named(&decode_from_memory(bytes).unwrap_err(), 1, variant);
}

fn damaged_not_variant(bytes: &[u8]) {
    let (_dir, path) = written(bytes);
    for error in [
        decode_from_path(&path).unwrap_err(),
        decode_from_memory(bytes).unwrap_err(),
    ] {
        assert!(!error.to_string().contains("TIFF variant"), "{error}");
    }
}

#[test]
fn a_relabelled_baseline_stream_is_damaged_not_a_variant() {
    for page in [
        rgb_page(with_frame(colour(16), 0xc3)),
        grey_page(with_frame(grey(16, 16), 0xc3)),
    ] {
        damaged_not_variant(&tiff_fixtures::build(&[page]).0);
    }
}

#[test]
fn differential_and_arithmetic_frames_are_named() {
    for (marker, name) in [
        (0xc5, "differential"),
        (0xc7, "differential"),
        (0xc9, "arithmetic-coded"),
        (0xcb, "arithmetic-coded"),
        (0xcd, "arithmetic-coded"),
        (0xcf, "arithmetic-coded"),
    ] {
        let bytes = tiff_fixtures::build(&[rgb_page(with_frame(colour(16), marker))]).0;
        refusals(
            &bytes,
            1,
            &format!("{name} JPEG compression is unsupported"),
        );
    }
}

#[test]
fn a_damaged_lossless_second_page_is_not_a_variant() {
    let bytes =
        tiff_fixtures::build(&[rgb_page(colour(16)), rgb_page(with_frame(colour(16), 0xc3))]).0;
    let (_dir, path) = written(&bytes);
    let mut pages = Vec::new();
    decode_frames(&path, |page| {
        pages.push(page);
        true
    })
    .unwrap();
    assert_eq!(pages.len(), 2);
    assert!(pages.remove(0).is_ok());
    let error = pages.remove(0).unwrap_err();
    assert!(!error.to_string().contains("TIFF variant"), "{error}");
}

#[test]
fn a_tile_with_a_damaged_lossless_frame_is_not_a_variant() {
    for chunks in [
        vec![
            colour(16),
            colour(16),
            colour(16),
            with_frame(colour(16), 0xc3),
        ],
        vec![
            with_frame(colour(16), 0xc3),
            colour(16),
            colour(16),
            colour(16),
        ],
    ] {
        damaged_not_variant(&chunked_tiff((32, 32), Some(16), 0, (8, 3, 6), &chunks));
    }
}

#[test]
fn inspect_and_header_do_not_name_a_lossless_frame_as_a_variant() {
    let bytes = tiff_fixtures::build(&[rgb_page(with_frame(colour(16), 0xc3))]).0;
    let (_dir, path) = written(&bytes);
    for outcome in [
        inspect_summary(&path, None).map(drop),
        read_summary_from_path(&path, None).map(drop),
    ] {
        if let Err(error) = outcome {
            assert!(!error.to_string().contains("TIFF variant"), "{error}");
        }
    }
}

#[test]
fn a_damaged_jpeg_stream_is_still_called_damaged() {
    let jpeg = colour(16);
    let sof = marker_at(&jpeg, 0xc0);
    for cut in [sof + 4, 10, 2] {
        for frame in [0xc0, 0xc3] {
            let mut stream = with_frame(jpeg.clone(), frame);
            stream.truncate(cut);
            let (_dir, path) = written(&tiff_fixtures::build(&[rgb_page(stream)]).0);
            let text = decode_from_path(&path).unwrap_err().to_string();
            assert!(!text.contains("TIFF variant"), "{text}");
        }
    }
}

#[test]
fn baseline_extended_and_progressive_frames_still_decode() {
    for marker in [0xc0, 0xc1] {
        let bytes = tiff_fixtures::build(&[rgb_page(with_frame(colour(16), marker))]).0;
        let (_dir, path) = written(&bytes);
        assert!(decode_from_path(&path).is_ok());
        assert!(inspect_summary(&path, None).is_ok());
    }
    let bytes = tiff_fixtures::build(&[rgb_page(with_frame(colour(16), 0xc2))]).0;
    let (_dir, path) = written(&bytes);
    if let Err(error) = decode_from_path(&path) {
        assert!(!error.to_string().contains("compression is unsupported"));
    }
}

fn with_second_frame(jpeg: &[u8], first: u8, second: u8) -> Vec<u8> {
    let sof = marker_at(jpeg, 0xc0);
    let end = sof + 2 + usize::from(u16::from_be_bytes([jpeg[sof + 2], jpeg[sof + 3]]));
    let mut copy = jpeg[sof..end].to_vec();
    copy[1] = second;
    let mut out = jpeg[..end].to_vec();
    out[sof + 1] = first;
    out.extend(copy);
    out.extend(&jpeg[end..]);
    out
}

#[test]
fn the_first_frame_marker_decides() {
    let lossless_first = with_second_frame(&colour(16), 0xc3, 0xc0);
    damaged_not_variant(&tiff_fixtures::build(&[rgb_page(lossless_first)]).0);
    let baseline_first = with_second_frame(&colour(16), 0xc0, 0xc3);
    let (_dir, path) = written(&tiff_fixtures::build(&[rgb_page(baseline_first)]).0);
    if let Err(error) = decode_from_path(&path) {
        assert!(!error.to_string().contains("compression is unsupported"));
    }
}

#[test]
fn only_a_compression_7_page_is_read_for_a_jpeg_frame() {
    let jpeg = with_frame(colour(16), 0xc3);
    for compression in [1, 5, 8, 32773] {
        let page = Page::new(
            16,
            16,
            jpeg.clone(),
            &[
                (258, &[8, 8, 8]),
                (259, &[compression]),
                (262, &[2]),
                (277, &[3]),
            ],
        );
        let bytes = tiff_fixtures::build(&[page]).0;
        let (_dir, path) = written(&bytes);
        let text = decode_from_path(&path)
            .err()
            .map(|error| error.to_string())
            .unwrap_or_default();
        assert!(!text.contains("JPEG compression is unsupported"), "{text}");
        let text = decode_from_memory(&bytes)
            .err()
            .map(|error| error.to_string())
            .unwrap_or_default();
        assert!(!text.contains("JPEG compression is unsupported"), "{text}");
    }
}
