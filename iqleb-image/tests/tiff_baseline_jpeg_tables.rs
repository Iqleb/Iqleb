#[path = "support/decoded.rs"]
mod decoded;
#[path = "support/icc_fixtures.rs"]
#[allow(dead_code)]
mod icc;
#[path = "support/lossless_jpeg_fixtures.rs"]
#[allow(dead_code)]
mod lossless;
#[path = "support/jpeg_tables_fixtures.rs"]
#[allow(dead_code)]
mod tables;

use decoded::rgb;
use image::codecs::jpeg::JpegEncoder;
use image::ExtendedColorType;
use iqleb_image::ImageError;
use iqleb_image::{decode_from_memory, DecodedImage};
use lossless::chunked_tiff;
use tables::{both, from_path, with_tables, with_tag};

fn pixels(width: usize, height: usize, seed: usize) -> Vec<u8> {
    (0..width * height * 3)
        .map(|index| ((index * 37 + seed * 101) % 251) as u8)
        .collect()
}

fn encoded(width: usize, height: usize, pixels: &[u8]) -> Vec<u8> {
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, 90)
        .encode(
            pixels,
            u32::try_from(width).unwrap(),
            u32::try_from(height).unwrap(),
            ExtendedColorType::Rgb8,
        )
        .unwrap();
    jpeg
}

fn reference(jpeg: &[u8]) -> Vec<u8> {
    image::load_from_memory(jpeg).unwrap().to_rgb8().into_raw()
}

fn split(jpeg: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let mut tables = vec![0xff, 0xd8];
    let mut rest = vec![0xff, 0xd8];
    let mut at = 2;
    while jpeg[at + 1] != 0xda {
        let end = at + 2 + usize::from(u16::from_be_bytes([jpeg[at + 2], jpeg[at + 3]]));
        let target = if matches!(jpeg[at + 1], 0xc4 | 0xdb) {
            &mut tables
        } else {
            &mut rest
        };
        target.extend(&jpeg[at..end]);
        at = end;
    }
    tables.extend([0xff, 0xd9]);
    rest.extend(&jpeg[at..]);
    (tables, rest)
}

fn page(
    tile: Option<usize>,
    chunks: &[(usize, usize, Vec<u8>)],
) -> (Vec<u8>, Vec<u8>, Vec<u8>, Vec<Vec<u8>>) {
    let jpegs: Vec<Vec<u8>> = chunks
        .iter()
        .map(|(width, height, pixels)| encoded(*width, *height, pixels))
        .collect();
    let (shared, _) = split(&jpegs[0]);
    let mut abbreviated = Vec::new();
    for jpeg in &jpegs {
        let (tables, rest) = split(jpeg);
        assert_eq!(tables, shared);
        assert!(!rest
            .windows(2)
            .any(|pair| pair == [0xff, 0xc4] || pair == [0xff, 0xdb]));
        abbreviated.push(rest);
    }
    let tiff = chunked_tiff((16, 18), tile, 8, (8, 3, 6), &abbreviated);
    let whole = chunked_tiff((16, 18), tile, 8, (8, 3, 6), &jpegs);
    (
        shared,
        tiff,
        whole,
        jpegs.iter().map(|jpeg| reference(jpeg)).collect(),
    )
}

fn strips() -> (Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>) {
    let rows = [8, 8, 2];
    let chunks: Vec<(usize, usize, Vec<u8>)> = rows
        .iter()
        .enumerate()
        .map(|(seed, rows)| (16, *rows, pixels(16, *rows, seed)))
        .collect();
    let (tables, tiff, whole, decoded) = page(None, &chunks);
    (tables, tiff, whole, decoded.concat())
}

fn tiles() -> (Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>) {
    let chunks: Vec<(usize, usize, Vec<u8>)> =
        (0..6).map(|seed| (8, 8, pixels(8, 8, seed))).collect();
    let (tables, tiff, whole, decoded) = page(Some(8), &chunks);
    let mut want = Vec::new();
    for row in 0..18 {
        for across in 0..2 {
            let start = (row % 8) * 8 * 3;
            want.extend(&decoded[(row / 8) * 2 + across][start..start + 24]);
        }
    }
    (tables, tiff, whole, want)
}

#[test]
fn baseline_tables_held_only_in_jpeg_tables_decode_strips_and_tiles() {
    for (tables, tiff, _, want) in [strips(), tiles()] {
        let image = from_path(&with_tables(tiff, &tables)).unwrap();
        assert_eq!(rgb(&image), want);
    }
}

#[test]
fn memory_decodes_baseline_jpeg_ycbcr_pages_like_the_path() {
    for (tables, tiff, whole, want) in [strips(), tiles()] {
        for bytes in [with_tables(tiff, &tables), whole] {
            let decoded: Vec<Vec<u8>> = both(&bytes)
                .iter()
                .map(|image| rgb(image.as_ref().unwrap()))
                .collect();
            assert_eq!(decoded, [want.clone(), want.clone()]);
        }
    }
}

#[test]
fn memory_keeps_the_icc_profile_of_a_baseline_jpeg_ycbcr_page() {
    let (tables, tiff, _, _) = strips();
    let profile = icc::rgb_profile();
    let bytes = with_tag(with_tables(tiff, &tables), 34675, &profile);
    for image in both(&bytes) {
        assert_eq!(image.unwrap().icc_profile(), Some(&profile[..]));
    }
}

fn without_app0(jpeg: &[u8]) -> Vec<u8> {
    let app0_end = 4 + usize::from(u16::from_be_bytes([jpeg[4], jpeg[5]]));
    [&jpeg[..2], &jpeg[app0_end..]].concat()
}

fn with_adobe_rgb(jpeg: &[u8]) -> Vec<u8> {
    [
        &jpeg[..2],
        b"\xff\xee\0\x0eAdobe\0\x64\0\0\0\0\0",
        &jpeg[2..],
    ]
    .concat()
}

#[test]
fn memory_treats_untransformed_pages_tagged_ycbcr_like_the_path() {
    for mark in [without_app0, |jpeg: &[u8]| {
        with_adobe_rgb(&without_app0(jpeg))
    }] {
        let jpegs: Vec<Vec<u8>> = [8, 8, 2]
            .iter()
            .enumerate()
            .map(|(seed, rows)| mark(&encoded(16, *rows, &pixels(16, *rows, seed))))
            .collect();
        let tiff = chunked_tiff((16, 18), None, 8, (8, 3, 6), &jpegs);
        let [path, memory] = <[_; 2]>::try_from(both(&tiff)).ok().unwrap();
        let path = path.as_ref().map(rgb).map_err(|_| ());
        let memory = memory.as_ref().map(rgb).map_err(|_| ());
        assert_eq!(memory, path);
    }
}

fn refused(cut: impl Fn(&[u8]) -> Vec<u8>) {
    refused_by(cut, from_path, |error| {
        matches!(error, ImageError::InvalidImage { .. })
    });
}

fn refused_by(
    cut: impl Fn(&[u8]) -> Vec<u8>,
    decode: impl Fn(&[u8]) -> Result<DecodedImage, ImageError>,
    variant: fn(&ImageError) -> bool,
) {
    for (tables, tiff, _, _) in [strips(), tiles()] {
        let Err(error) = decode(&with_tables(tiff, &cut(&tables))) else {
            panic!("damaged JPEGTables must not decode");
        };
        assert!(variant(&error), "{error:?}");
        assert!(
            error.to_string().contains("compressed data is corrupt"),
            "{error}"
        );
    }
}

#[test]
fn baseline_jpeg_tables_without_a_start_marker_are_refused_as_damaged() {
    refused(|tables| tables[2..].to_vec());
}

#[test]
fn baseline_jpeg_tables_cut_short_are_refused_as_damaged() {
    for cut in [6, 40, 80, 200] {
        refused(|tables| tables[..cut].to_vec());
    }
}

#[test]
fn memory_refuses_damaged_baseline_jpeg_tables_as_damaged() {
    let variant = |error: &ImageError| matches!(error, ImageError::InvalidImageData { .. });
    refused_by(|tables| tables[2..].to_vec(), decode_from_memory, variant);
    for cut in [6, 40, 80, 200] {
        refused_by(|tables| tables[..cut].to_vec(), decode_from_memory, variant);
    }
}
