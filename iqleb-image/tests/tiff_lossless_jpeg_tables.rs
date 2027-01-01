#[path = "support/decoded.rs"]
mod decoded;
#[path = "support/lossless_jpeg_fixtures.rs"]
#[allow(dead_code)]
mod lossless;
#[path = "support/jpeg_tables_fixtures.rs"]
mod tables;

use decoded::rgb;
use iqleb_image::ImageError;
use lossless::{chunked_tiff, entropy, headers, pattern, table, Spec};
use tables::{both, with_tables};

fn tableless(spec: &Spec, width: usize, height: usize, samples: &[u16]) -> Vec<u8> {
    let mut jpeg = vec![0xff, 0xd8];
    jpeg.extend(&headers(spec, width, height, 3)[2 + table().len()..]);
    jpeg.extend(entropy(spec, width, height, 3, samples));
    jpeg.extend([0xff, 0xd9]);
    jpeg
}

fn jpeg_tables() -> Vec<u8> {
    let mut tables = vec![0xff, 0xd8];
    tables.extend(table());
    tables.extend([0xff, 0xd9]);
    tables
}

fn strips(tables: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let spec = Spec::new(8, 5);
    let rows = [7, 7, 2];
    let samples: Vec<Vec<u16>> = rows.iter().map(|r| pattern(16 * r * 3, 8)).collect();
    let chunks: Vec<Vec<u8>> = rows
        .iter()
        .zip(&samples)
        .map(|(r, s)| tableless(&spec, 16, *r, s))
        .collect();
    let tiff = chunked_tiff((16, 16), None, 7, (8, 3, 2), &chunks);
    let want = samples.concat().iter().map(|v| *v as u8).collect();
    (with_tables(tiff, tables), want)
}

fn tiles(tables: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let spec = Spec::new(8, 7);
    let samples: Vec<Vec<u16>> = (0..4)
        .map(|index| pattern(8 * 8 * 3 + index, 8)[index..].to_vec())
        .collect();
    let chunks: Vec<Vec<u8>> = samples.iter().map(|s| tableless(&spec, 8, 8, s)).collect();
    let tiff = chunked_tiff((16, 16), Some(8), 0, (8, 3, 2), &chunks);
    let mut want = Vec::new();
    for row in 0..16 {
        for across in 0..2 {
            let start = (row % 8) * 8 * 3;
            let tile = &samples[(row / 8) * 2 + across];
            want.extend(tile[start..start + 24].iter().map(|v| *v as u8));
        }
    }
    (with_tables(tiff, tables), want)
}

#[test]
fn huffman_tables_held_only_in_jpeg_tables_decode_strips_and_tiles() {
    for (bytes, want) in [strips(&jpeg_tables()), tiles(&jpeg_tables())] {
        for image in both(&bytes) {
            assert_eq!(rgb(&image.unwrap()), want);
        }
    }
}

#[test]
fn jpeg_tables_without_an_end_marker_still_decode() {
    let tables = &jpeg_tables()[..2 + table().len()];
    for (bytes, want) in [strips(tables), tiles(tables)] {
        for image in both(&bytes) {
            assert_eq!(rgb(&image.unwrap()), want);
        }
    }
}

fn refused(tables: &[u8], sentence: &str) {
    for (bytes, _) in [strips(tables), tiles(tables)] {
        for outcome in both(&bytes) {
            let Err(error) = outcome else {
                panic!("damaged JPEGTables must not decode");
            };
            assert!(
                matches!(
                    error,
                    ImageError::InvalidImage { .. } | ImageError::InvalidImageData { .. }
                ),
                "{error:?}"
            );
            assert!(error.to_string().contains(sentence), "{error}");
        }
    }
}

#[test]
fn jpeg_tables_without_a_start_marker_are_refused_as_damaged() {
    refused(&jpeg_tables()[2..], "does not start with SOI");
    refused(&[0xff, 0xc4], "does not start with SOI");
}

#[test]
fn jpeg_tables_cut_short_are_refused_as_damaged() {
    let whole = jpeg_tables();
    let segment_end = 2 + table().len();
    for cut in [6, 12, segment_end - 1] {
        refused(&whole[..cut], "cut short");
    }
    refused(&whole[..3], "stream is cut short");
    refused(&whole[..1], "isn't a valid TIFF image");
}
