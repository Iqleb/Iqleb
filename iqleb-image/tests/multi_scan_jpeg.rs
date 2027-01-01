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
    decode_frames, decode_from_memory, decode_from_path, read_header_from_memory,
    read_header_from_path, ImageError,
};
use multi_scan_fixtures::*;

const PROGRESSIVE: &[u8] = include_bytes!("support/progressive.jpg");
const REFUSAL: &str = "multi-scan sequential JPEG is not supported";

fn chunked_tiff(width: usize, height: usize, tile: Option<usize>, chunks: &[Vec<u8>]) -> Vec<u8> {
    let rows_per_strip = height / chunks.len();
    lossless_jpeg_fixtures::chunked_tiff((width, height), tile, rows_per_strip, (8, 3, 6), chunks)
}

fn refused(error: ImageError) {
    let text = error.to_string();
    assert!(text.contains(REFUSAL), "{text}");
}

fn tiff_with(jpeg: Vec<u8>, photometric: u16) -> Vec<u8> {
    let page = tiff_fixtures::Page::new(
        16,
        16,
        jpeg,
        &[
            (258, &[8, 8, 8]),
            (259, &[7]),
            (262, &[photometric]),
            (277, &[3]),
        ],
    );
    tiff_fixtures::build(&[page]).0
}

fn written(name: &str, bytes: &[u8]) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, bytes).unwrap();
    (dir, path)
}

#[test]
fn a_multi_scan_sequential_jpeg_is_refused_from_memory() {
    for jpeg in [
        subsampled(),
        unsubsampled(),
        extended(subsampled()),
        extended(unsubsampled()),
    ] {
        refused(decode_from_memory(&jpeg).unwrap_err());
        let header = read_header_from_memory(&jpeg).unwrap();
        assert_eq!((header.width, header.height), (16, 16));
    }
}

#[test]
fn a_multi_scan_sequential_jpeg_is_refused_naming_the_file() {
    let (_dir, path) = written("scans.jpg", &subsampled());
    let text = decode_from_path(&path).unwrap_err().to_string();
    assert!(text.contains("scans.jpg"), "{text}");
    assert!(text.contains(REFUSAL), "{text}");
    let header = read_header_from_path(&path).unwrap();
    assert_eq!((header.width, header.height), (16, 16));
}

#[test]
fn a_jpeg_compressed_tiff_page_with_a_multi_scan_strip_is_refused() {
    for jpeg in [subsampled(), extended(subsampled())] {
        let (_dir, path) = written("scans.tif", &tiff_with(jpeg.clone(), 6));
        let text = decode_from_path(&path).unwrap_err().to_string();
        assert!(
            text.contains("scans.tif") && text.contains(REFUSAL),
            "{text}"
        );
        refused(decode_from_memory(&tiff_with(jpeg, 2)).unwrap_err());
    }
    let (_dir, path) = written("scans.tif", &tiff_with(subsampled(), 6));
    let mut pages = Vec::new();
    decode_frames(&path, |page| {
        pages.push(page);
        true
    })
    .unwrap();
    refused(pages.remove(0).unwrap_err());
}

#[test]
fn single_scan_and_progressive_jpegs_still_decode() {
    for jpeg in [colour(16), grey(16, 16), PROGRESSIVE.to_vec()] {
        assert!(decode_from_memory(&jpeg).is_ok());
        assert!(read_header_from_memory(&jpeg).is_ok());
    }
}

#[test]
fn a_jpeg_compressed_tiff_page_with_a_single_scan_strip_still_decodes() {
    let tiff = tiff_with(colour(16), 6);
    let (_dir, path) = written("single.tif", &tiff);
    assert!(decode_from_path(&path).is_ok());
}

#[test]
fn a_repeated_scan_after_an_interleaved_one_is_not_refused() {
    let jpeg = colour(16);
    let sos = marker_at(&jpeg, 0xda);
    let repeated = [
        &jpeg[..jpeg.len() - 2],
        &jpeg[sos..jpeg.len() - 2],
        &[0xff, 0xd9],
    ]
    .concat();
    assert!(decode_from_memory(&repeated).is_ok());
}

#[test]
fn a_progressive_frame_is_never_refused_as_a_multi_scan_sequential_jpeg() {
    let mut jpeg = subsampled();
    let sof = marker_at(&jpeg, 0xc0);
    jpeg[sof + 1] = 0xc2;
    if let Err(error) = decode_from_memory(&jpeg) {
        assert!(!error.to_string().contains(REFUSAL), "{error}");
    }
    assert!(!read_header_from_memory(&jpeg)
        .err()
        .is_some_and(|error| error.to_string().contains(REFUSAL)));
}

#[test]
fn a_multi_scan_second_strip_or_tile_is_refused_naming_the_page() {
    let layouts = [
        (16, 32, None, vec![colour(16), subsampled()]),
        (32, 16, Some(16), vec![colour(16), subsampled()]),
        (32, 16, Some(16), vec![subsampled(), colour(16)]),
    ];
    for (width, height, tile, chunks) in layouts {
        let (_dir, path) = written("chunks.tif", &chunked_tiff(width, height, tile, &chunks));
        let text = decode_from_path(&path).unwrap_err().to_string();
        assert!(text.contains("page 1") && text.contains(REFUSAL), "{text}");
    }
}

#[test]
fn single_scan_strips_and_tiles_still_decode_unchanged() {
    let single = decode_from_memory(&colour(16)).unwrap().to_rgba8();
    let (_dir, one) = written("one.tif", &tiff_with(colour(16), 6));
    let (_, _, expected) = decode_from_path(&one).unwrap().to_rgba8();
    assert_eq!(single.0, 16);
    let layouts = [(16, 32, None), (32, 16, Some(16))];
    for (width, height, tile) in layouts {
        let tiff = chunked_tiff(width, height, tile, &[colour(16), colour(16)]);
        let (_dir, path) = written("chunks.tif", &tiff);
        let (decoded_width, decoded_height, pixels) = decode_from_path(&path).unwrap().to_rgba8();
        assert_eq!(
            (decoded_width, decoded_height),
            (width as u32, height as u32)
        );
        let row = 16 * 4;
        let rows: Vec<&[u8]> = pixels.chunks(row * (width / 16)).collect();
        for (index, chunk_row) in rows.iter().enumerate() {
            let source = &expected[(index % 16) * row..][..row];
            assert!(chunk_row.chunks(row).all(|part| part == source), "{index}");
        }
    }
}
