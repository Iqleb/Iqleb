use std::io::Cursor;

use tiff::encoder::{colortype::Gray8, Compression, DeflateLevel, TiffEncoder};

use super::support::write_fixture;
use super::*;

#[path = "../../../tests/support/tiff_walk_fixtures.rs"]
mod fixtures;

use fixtures::{entry, heavy_tiff, long, pages, strip, HEAVY_PAGES};

const IFD_KIND: u16 = 13;

fn padded_jpeg(length: usize) -> Vec<u8> {
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new(&mut jpeg)
        .encode(&[128], 1, 1, image::ExtendedColorType::L8)
        .unwrap();
    let mut padded = jpeg[..2].to_vec();
    while padded.len() + jpeg.len() < length {
        padded.extend([0xFF, 0xE9, 0xFF, 0xFF]);
        padded.resize(padded.len() + 0xFFFD, 0);
    }
    padded.extend(&jpeg[2..]);
    padded
}

fn jpeg_pages(count: usize, length: usize, kind: u16) -> Vec<u8> {
    let jpeg = padded_jpeg(length);
    pages(count, &jpeg, |at| strip(1, at, jpeg.len(), 7, kind))
}

fn stored_deflate(length: usize) -> Vec<u8> {
    let mut stream = vec![0x78, 0x01];
    for _ in 0..length / 5 {
        stream.extend([0, 0, 0, 0xFF, 0xFF]);
    }
    stream.extend([1, 0, 0, 0xFF, 0xFF, 0, 0, 0, 1]);
    stream
}

fn converted(bytes: &[u8]) -> (Result<(), ImageError>, usize) {
    let (_dir, path) = write_fixture(bytes, "pages.tif");
    let mut images = 0;
    let outcome = decode_pages(&path, |page| {
        images += usize::from(page.is_ok());
        true
    });
    (outcome, images)
}

fn refused(bytes: &[u8]) -> bool {
    let (_dir, path) = write_fixture(bytes, "pages.tif");
    let mut refused = false;
    decode_pages(&path, |page| {
        refused |= matches!(page, Err(ImageError::InvalidImage { .. }));
        true
    })
    .unwrap();
    refused
}

#[test]
fn later_damage_keeps_earlier_pages() {
    let mut bytes = pages(1, &vec![0xFF; 1 << 20], |at| strip(1, at, 1, 1, 4));
    let end = bytes.len();
    bytes[end - 4..].copy_from_slice(&1000u32.to_le_bytes());
    let (_dir, path) = write_fixture(&bytes, "pages.tif");
    assert_eq!(page_count(&path).unwrap(), 2);
    assert!(decode_page(&path, 0).is_ok());
    assert!(matches!(
        decode_page(&path, 1),
        Err(ImageError::UnsupportedTiffPage { page: 2, .. })
    ));
}

#[test]
fn over_bound_inputs_are_refused() {
    for kind in [4, IFD_KIND] {
        assert!(refused(&jpeg_pages(64, 256 << 10, kind)), "{kind}");
    }
}

#[test]
fn failed_pages_are_bounded() {
    let stream = stored_deflate(1 << 20);
    assert!(refused(&pages(32, &stream, |at| strip(
        1024,
        at,
        stream.len(),
        8,
        4
    ))));
}

#[test]
fn pages_with_their_own_small_strips_are_read() {
    let mut bytes = Cursor::new(Vec::new());
    let mut encoder = TiffEncoder::new(&mut bytes)
        .unwrap()
        .with_compression(Compression::Deflate(DeflateLevel::Best));
    for _ in 0..24 {
        let mut page = encoder.new_image::<Gray8>(16, 1500).unwrap();
        page.rows_per_strip(1).unwrap();
        page.write_data(&vec![0; 16 * 1500]).unwrap();
    }
    let (outcome, images) = converted(&bytes.into_inner());
    assert!(outcome.is_ok(), "{outcome:?}");
    assert_eq!(images, 24);
}

#[test]
fn ordinary_layouts_are_read() {
    let shared = pages(16, &vec![7; 1 << 20], |at| {
        let mut entries = strip(1024, at, 1 << 20, 1, 4);
        entries.push(entry(34675, 7, 200 << 10, at));
        entries
    });
    let small = pages(512, &[7; 16], |at| strip(1, at, 16, 1, 4));
    for (bytes, expected) in [
        (shared, 16),
        (small, 512),
        (jpeg_pages(64, 0, 4), 64),
        (typed_list(1, 256 << 10), 1),
    ] {
        let (outcome, images) = converted(&bytes);
        assert!(outcome.is_ok(), "{outcome:?}");
        assert_eq!(images, expected);
    }
}

fn typed_list(count: usize, values: usize) -> Vec<u8> {
    let list: Vec<u8> = std::iter::repeat_n(1u16.to_le_bytes(), values)
        .flatten()
        .collect();
    pages(count, &list, |at| {
        let mut entries = strip(1, at, 1, 1, 4);
        entries.push(entry(339, 3, values as u32, at));
        entries
    })
}

fn counting_cost(count: usize, values: usize) -> u64 {
    let (_dir, path) = write_fixture(&typed_list(count, values), "pages.tif");
    let before = page_work::bytes_read();
    let _ = page_count(&path);
    page_work::bytes_read() - before
}

fn converting_cost(count: usize, length: usize) -> u64 {
    let bytes = jpeg_pages(count, length, IFD_KIND);
    let before = page_work::bytes_read();
    let _ = converted(&bytes);
    page_work::bytes_read() - before
}

#[test]
fn counting_work_grows_linearly() {
    let (small, large) = (counting_cost(32, 48 << 10), counting_cost(256, 384 << 10));
    assert!(small > 0);
    assert!(large <= 9 * small, "{small} grew to {large}");
}

#[test]
fn converting_work_grows_linearly() {
    let (small, large) = (
        converting_cost(32, 512 << 10),
        converting_cost(256, 4 << 20),
    );
    assert!(small > 0);
    assert!(large <= 9 * small, "{small} grew to {large}");
}

#[test]
fn derived_data_is_counted_as_work() {
    let rows = 1u32 << 18;
    let bytes = pages(64, &vec![0; 1 << 19], |_| {
        vec![
            long(256, 1),
            long(257, rows),
            entry(258, 3, 1, 8),
            long(262, 999),
            entry(273, 3, rows, u32::MAX - 15),
            long(278, 1),
        ]
    });
    let (_dir, path) = write_fixture(&bytes, "pages.tif");
    assert!(matches!(
        page_count(&path),
        Err(ImageError::InvalidImage { .. })
    ));
}

#[test]
fn the_refusal_reaches_every_remaining_page() {
    let (_dir, path) = write_fixture(&heavy_tiff(), "pages.tif");
    let mut pages = Vec::new();
    decode_pages(&path, |page| {
        pages.push(page.is_ok());
        true
    })
    .unwrap();
    let read = pages.iter().take_while(|ok| **ok).count();
    assert_eq!(pages.len(), HEAVY_PAGES);
    assert!(read > 0 && read < HEAVY_PAGES, "{read}");
    assert!(!pages[read..].contains(&true), "{pages:?}");
}

#[test]
fn walks_started_by_the_caller_are_not_counted() {
    let bytes = pages(64, &[7; 16], |at| strip(1, at, 16, 1, 4));
    let (_dir, path) = write_fixture(&bytes, "pages.tif");
    let mut read = 0;
    decode_pages(&path, |page| {
        read += usize::from(page.is_ok());
        for _ in 0..64 {
            page_count(&path).unwrap();
        }
        true
    })
    .unwrap();
    assert_eq!(read, 64);
}
