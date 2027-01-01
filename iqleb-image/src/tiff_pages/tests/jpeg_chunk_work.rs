use super::super::chunk_work::{distinct_chunks, BYTES_READ};
use super::super::lossless_page::decoded_page;
use super::support::write_fixture;
use crate::decode_from_path;

#[path = "../../../tests/support/lossless_jpeg_fixtures.rs"]
#[allow(dead_code)]
mod lossless;
#[path = "../../../tests/support/strip_list_fixtures.rs"]
mod strip_lists;

fn bytes_read(strips: usize, padding: usize, count: Option<usize>) -> (u64, bool) {
    let spec = lossless::Spec::new(8, 1);
    let row = lossless::encode(&spec, 8, 1, 1, &lossless::pattern(8, 8));
    let row = strip_lists::padded(&row, padding);
    let places = vec![(0, count.unwrap_or(row.len())); strips];
    let tiff = strip_lists::strips((8, 1, 1), &places, &row);
    let (_dir, path) = write_fixture(&tiff, "strips.tif");
    BYTES_READ.set(0);
    let read = decode_from_path(&path).is_ok();
    (BYTES_READ.get(), read)
}

fn tiled(tiles: usize, across: usize, padding: usize) -> Vec<u8> {
    let spec = lossless::Spec::new(8, 1);
    let tile = lossless::encode(&spec, across, 1, 1, &lossless::pattern(across, 8));
    let tile = strip_lists::padded(&tile, padding);
    let places = vec![(0, tile.len()); tiles];
    strip_lists::tiles((1, tiles as u32), (across as u32, 1), &places, &tile)
}

fn tiled_bytes_read(tiles: usize, across: usize, padding: usize) -> (u64, bool) {
    let (_dir, path) = write_fixture(&tiled(tiles, across, padding), "tiles.tif");
    BYTES_READ.set(0);
    let read = decode_from_path(&path).is_ok();
    (BYTES_READ.get(), read)
}

#[test]
fn the_fifth_family_is_refused_before_it_is_read() {
    assert_eq!(tiled_bytes_read(512, 8192, 60_000), (0, false));
}

#[test]
fn the_sixth_family_is_refused_by_the_page_decoder() {
    let spec = lossless::Spec::new(8, 1);
    let mut tile = lossless::encode(&spec, 8192, 1, 1, &lossless::pattern(8192, 8));
    tile.resize(tile.len() + 60_000, 0);
    let places = vec![(0, tile.len()); 512];
    let tiff = strip_lists::tiles((1, 512), (8192, 1), &places, &tile);
    let ifd = u32::from_le_bytes(tiff[4..8].try_into().unwrap());
    let length = tiff.len() as u64;
    BYTES_READ.set(0);
    let mut source = std::io::Cursor::new(tiff);
    let page = decoded_page(&mut source, u64::from(ifd), true, false, length, false);
    assert_eq!((BYTES_READ.get(), page.is_err()), (0, true));
}

#[test]
fn the_seventh_family_grows_linearly() {
    let ((small, first), (large, second)) =
        (tiled_bytes_read(64, 512, 0), tiled_bytes_read(512, 512, 0));
    assert!(first && second && small > 0);
    assert!(large <= 9 * small, "{small} bytes grew to {large}");
}

#[test]
fn the_first_family_grows_linearly() {
    let ((small, first), (large, second)) = (bytes_read(64, 0, None), bytes_read(512, 0, None));
    assert!(first && second && small > 0);
    assert!(large <= 9 * small, "{small} bytes grew to {large}");
}

#[test]
fn the_second_family_is_refused_before_it_is_read() {
    assert_eq!(bytes_read(512, 64_000, None), (0, false));
}

#[test]
fn the_third_family_is_read_no_further_than_its_length() {
    let (read, _) = bytes_read(64, 50_000, Some(300));
    assert!((1..=600).contains(&read), "{read} bytes");
}

#[test]
fn the_fourth_family_is_read_no_further_than_its_header() {
    let mut row = Vec::new();
    image::codecs::jpeg::JpegEncoder::new(&mut row)
        .encode(&[90; 8], 8, 1, image::ExtendedColorType::L8)
        .unwrap();
    row.resize(row.len() + 50_000, 0);
    let tiff = strip_lists::strips((8, 1, 1), &[(0, row.len())], &row);
    let (_dir, path) = write_fixture(&tiff, "strip.tif");
    BYTES_READ.set(0);
    decode_from_path(&path).unwrap();
    let read = BYTES_READ.get();
    assert!((1..=5_000).contains(&read), "{read} bytes");
}

#[test]
fn the_limits_are_accepted_and_one_more_is_not() {
    let spare = 2 * 4096;
    let accepted = |counts: [u64; 2], same: bool, tables, length, pixels| {
        let offsets = [0, u64::from(!same)];
        distinct_chunks(&offsets, &counts, tables, length, pixels).is_ok()
    };
    assert!(accepted([14_000, spare + 6_000], false, 0, 20_000, 0));
    assert!(!accepted([14_000, spare + 6_001], false, 0, 20_000, 0));
    assert!(accepted([spare + 160; 2], true, 0, spare + 160, 10));
    assert!(!accepted([spare + 161; 2], true, 0, spare + 161, 10));
    assert!(accepted([1, 1], true, 4096, 100, 1));
    assert!(!accepted([1, 1], true, 4105, 100, 1));
}

#[test]
fn each_chunk_is_listed_once_in_its_order() {
    let chunks = distinct_chunks(&[30, 8, 30, 8], &[2, 3, 2, 4], 0, 100, 100).unwrap();
    assert_eq!(chunks, [(30, 2), (8, 3), (8, 4)]);
}

#[test]
fn a_wide_frame_must_be_inside_the_declared_chunk() {
    let spec = lossless::Spec::new(12, 1);
    let row = lossless::encode(&spec, 8, 1, 1, &lossless::pattern(8, 12));
    let patched = |row: &[u8], count| {
        let tiff = strip_lists::strips((8, 1, 1), &[(0, count)], row);
        let ifd = u32::from_le_bytes(tiff[4..8].try_into().unwrap());
        let mut source = std::io::Cursor::new(tiff);
        super::super::lossless_page::precision_patch(&mut source, u64::from(ifd), true, false)
            .unwrap()
            .is_some()
    };
    assert!(!patched(&row, 2));
    let padded = strip_lists::padded(&row, 60_000);
    assert!(patched(&padded, padded.len()));
}
