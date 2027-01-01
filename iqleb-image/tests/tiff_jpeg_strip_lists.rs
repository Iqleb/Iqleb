#[path = "support/lossless_jpeg_fixtures.rs"]
#[allow(dead_code)]
mod lossless;
#[path = "support/strip_list_fixtures.rs"]
mod strip_lists;
#[path = "support/jpeg_tables_fixtures.rs"]
#[allow(dead_code)]
mod tables;

use image::codecs::jpeg::JpegEncoder;
use image::ExtendedColorType;
use lossless::{encode, pattern, Spec};
use strip_lists::{padded, strips, tiles};
use tables::{both, from_path, with_tables};

const WIDTH: usize = 8;
const STRIPS: usize = 64;

fn lossless_row() -> Vec<u8> {
    encode(&Spec::new(8, 1), WIDTH, 1, 1, &pattern(WIDTH, 8))
}

fn baseline_row() -> Vec<u8> {
    let mut jpeg = Vec::new();
    JpegEncoder::new(&mut jpeg)
        .encode(&[90; WIDTH], WIDTH as u32, 1, ExtendedColorType::L8)
        .unwrap();
    jpeg
}

fn with_tail(row: &[u8]) -> Vec<u8> {
    let mut row = row.to_vec();
    row.resize(row.len() + 100_000, 0);
    row
}

fn page(places: &[(usize, usize)], data: &[u8]) -> Vec<u8> {
    strips((WIDTH as u32, 1, 1), places, data)
}

fn assert_refused(tiff: &[u8]) {
    for result in both(tiff) {
        let error = format!("{:?}", result.expect_err("a refusal"));
        assert!(error.contains("JPEG data does not fit its page"), "{error}");
    }
}

#[test]
fn the_first_family_is_read() {
    for row in [lossless_row(), baseline_row()] {
        let single = both(&page(&[(0, row.len())], &row));
        let whole = both(&page(&[(0, row.len()); STRIPS], &row));
        for (single, whole) in single.into_iter().zip(whole) {
            let (_, _, pixels) = single.unwrap().to_rgba8();
            let expected = (WIDTH as u32, STRIPS as u32, pixels.repeat(STRIPS));
            assert_eq!(whole.unwrap().to_rgba8(), expected);
        }
    }
}

#[test]
fn the_second_family_is_read() {
    for row in [lossless_row(), baseline_row()] {
        let row = with_tail(&row);
        for image in both(&page(&[(0, row.len())], &row)) {
            image.unwrap();
        }
    }
}

#[test]
fn the_third_family_is_refused() {
    for row in [lossless_row(), baseline_row()] {
        let row = with_tail(&row);
        assert_refused(&page(&[(0, row.len()); STRIPS], &row));
    }
}

#[test]
fn the_fourth_family_is_refused() {
    for row in [lossless_row(), baseline_row()] {
        let row = with_tail(&row);
        let places: Vec<_> = (0..STRIPS).map(|less| (0, row.len() - less)).collect();
        let mut data = row.clone();
        data.extend([0; STRIPS]);
        assert_refused(&page(&places, &data));
    }
}

#[test]
fn the_fifth_family_is_refused() {
    for row in [lossless_row(), baseline_row()] {
        let tables = padded(&[0xff, 0xd8, 0xff, 0xd9], 100_000);
        assert_refused(&with_tables(page(&[(0, row.len()); STRIPS], &row), &tables));
    }
}

#[test]
fn the_sixth_family_is_refused() {
    const ACROSS: usize = 8192;
    let samples = pattern(ACROSS, 8);
    let lossless = encode(&Spec::new(8, 1), ACROSS, 1, 1, &samples);
    let mut baseline = Vec::new();
    JpegEncoder::new(&mut baseline)
        .encode(&[90; ACROSS], ACROSS as u32, 1, ExtendedColorType::L8)
        .unwrap();
    for tile in [lossless, baseline] {
        let tile = padded(&tile, 60_000);
        let places = [(0, tile.len()); 512];
        assert_refused(&tiles((1, 512), (ACROSS as u32, 1), &places, &tile));
    }
}

#[test]
fn a_page_cut_off_in_its_data_still_ends_too_early() {
    for row in [lossless_row(), baseline_row()] {
        let tiff = page(&[(0, row.len() + 100_000)], &row);
        let error = format!("{:?}", from_path(&tiff).expect_err("a cut page"));
        assert!(error.contains("UnexpectedEof"), "{error}");
    }
}

#[test]
fn lossless_frames_after_long_metadata_keep_their_pixels() {
    let row = lossless_row();
    let expected = from_path(&page(&[(0, row.len())], &row))
        .unwrap()
        .to_rgba8();
    for size in [60_000, 100_000] {
        let padded = padded(&row, size);
        let places = [(0, padded.len())];
        for tiff in [
            page(&places, &padded),
            tiles((8, 1), (8, 1), &places, &padded),
        ] {
            for result in both(&tiff) {
                assert_eq!(result.unwrap().to_rgba8(), expected);
            }
        }
    }
}
