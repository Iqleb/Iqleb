#[path = "support/tiff_fixtures.rs"]
#[allow(dead_code)]
mod tiff_fixtures;

#[path = "support/lossless_jpeg_fixtures.rs"]
#[allow(dead_code)]
mod lossless;

use iqleb_image::{
    decode_frames, decode_from_memory, decode_from_path, inspect_summary, ColorType, DecodedImage,
    EncodeFormat, ImageError, ImageOptions,
};
use lossless::{chunked_tiff, encode, expected, pattern, Spec};
use tiff_fixtures::Page;

fn hand_assembled() -> Vec<u8> {
    let mut jpeg = vec![0xff, 0xd8, 0xff, 0xc4, 0, 22, 0, 0, 3];
    jpeg.extend([0; 14]);
    jpeg.extend([0, 1, 2]);
    jpeg.extend([0xff, 0xc3, 0, 11, 8, 0, 1, 0, 2, 1, 1, 0x11, 0]);
    jpeg.extend([0xff, 0xda, 0, 8, 1, 1, 0, 1, 0, 0]);
    jpeg.extend([0xa7, 0xff, 0xd9]);
    jpeg
}

fn written(bytes: &[u8]) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("scan.tif");
    std::fs::write(&path, bytes).unwrap();
    (dir, path)
}

fn both(bytes: &[u8]) -> Vec<DecodedImage> {
    let (_dir, path) = written(bytes);
    vec![
        decode_from_path(&path).unwrap(),
        decode_from_memory(bytes).unwrap(),
    ]
}

fn raw8(image: &DecodedImage, channels: usize) -> Vec<u8> {
    image
        .to_rgba8()
        .2
        .chunks(4)
        .flat_map(|pixel| {
            if channels == 1 {
                vec![pixel[0]]
            } else {
                pixel[..3].to_vec()
            }
        })
        .collect()
}

fn raw16(image: &DecodedImage) -> Vec<u16> {
    let png =
        iqleb_image::encode_to_memory(EncodeFormat::Png, image, ImageOptions::default()).unwrap();
    let decoded = image::load_from_memory(&png).unwrap();
    match decoded.color() {
        image::ColorType::L16 => decoded.into_luma16().into_raw(),
        _ => decoded.into_rgb16().into_raw(),
    }
}

fn grey_page(width: u32, height: u32, bits: u16, jpeg: Vec<u8>) -> Vec<u8> {
    let page = Page::new(
        width,
        height,
        jpeg,
        &[(258, &[bits]), (259, &[7]), (262, &[1]), (277, &[1])],
    );
    tiff_fixtures::build(&[page]).0
}

fn rgb_page(width: u32, height: u32, bits: u16, jpeg: Vec<u8>) -> Vec<u8> {
    let page = Page::new(
        width,
        height,
        jpeg,
        &[
            (258, &[bits, bits, bits]),
            (259, &[7]),
            (262, &[2]),
            (277, &[3]),
        ],
    );
    tiff_fixtures::build(&[page]).0
}

#[test]
fn a_hand_assembled_grey_stream_decodes_to_its_samples() {
    for image in both(&grey_page(2, 1, 8, hand_assembled())) {
        assert_eq!(image.color_type(), ColorType::L8);
        assert_eq!(raw8(&image, 1), [130, 131]);
    }
}

#[test]
fn every_predictor_decodes_8_bit_grey_and_rgb() {
    for predictor in 1..=7 {
        let spec = Spec::new(8, predictor);
        let grey: Vec<u16> = pattern(16 * 16, 8);
        let jpeg = encode(&spec, 16, 16, 1, &grey);
        for image in both(&grey_page(16, 16, 8, jpeg)) {
            let want: Vec<u8> = grey.iter().map(|v| *v as u8).collect();
            assert_eq!(raw8(&image, 1), want, "predictor {predictor}");
        }
        let colour: Vec<u16> = pattern(16 * 16 * 3, 8);
        let jpeg = encode(&spec, 16, 16, 3, &colour);
        for image in both(&rgb_page(16, 16, 8, jpeg)) {
            let want: Vec<u8> = colour.iter().map(|v| *v as u8).collect();
            assert_eq!(raw8(&image, 3), want, "predictor {predictor}");
        }
    }
}

#[test]
fn a_point_transform_shifts_the_samples_back_up() {
    let mut spec = Spec::new(8, 4);
    spec.shift = 2;
    let grey = pattern(16 * 16, 8);
    let jpeg = encode(&spec, 16, 16, 1, &grey);
    let want: Vec<u8> = expected(&spec, &grey).iter().map(|v| *v as u8).collect();
    for image in both(&grey_page(16, 16, 8, jpeg)) {
        assert_eq!(raw8(&image, 1), want);
    }
}

#[test]
fn restart_intervals_reset_the_prediction() {
    for restart in [16, 32, 5, 1] {
        let mut spec = Spec::new(8, 7);
        spec.restart = restart;
        let colour = pattern(16 * 16 * 3, 8);
        let jpeg = encode(&spec, 16, 16, 3, &colour);
        let want: Vec<u8> = colour.iter().map(|v| *v as u8).collect();
        for image in both(&rgb_page(16, 16, 8, jpeg)) {
            assert_eq!(raw8(&image, 3), want, "restart {restart}");
        }
    }
}

#[test]
fn twelve_and_sixteen_bit_pages_keep_their_sample_values() {
    for precision in [12u8, 16] {
        let spec = Spec::new(precision, 6);
        let grey = pattern(16 * 16, precision);
        let jpeg = encode(&spec, 16, 16, 1, &grey);
        for image in both(&grey_page(16, 16, u16::from(precision), jpeg)) {
            assert_eq!(image.color_type(), ColorType::L16);
            assert_eq!(raw16(&image), grey, "{precision}-bit grey");
        }
        let colour = pattern(16 * 16 * 3, precision);
        let jpeg = encode(&spec, 16, 16, 3, &colour);
        for image in both(&rgb_page(16, 16, u16::from(precision), jpeg)) {
            assert_eq!(image.color_type(), ColorType::Rgb16);
            assert_eq!(raw16(&image), colour, "{precision}-bit rgb");
        }
    }
}

#[test]
fn strips_and_tiles_assemble_in_order() {
    let spec = Spec::new(8, 5);
    let strips: Vec<Vec<u8>> = (0..3)
        .map(|index| {
            let rows = if index == 2 { 2 } else { 7 };
            encode(&spec, 16, rows, 3, &pattern(16 * rows * 3, 8))
        })
        .collect();
    let all: Vec<u16> = (0..3)
        .flat_map(|index| pattern(16 * if index == 2 { 2 } else { 7 } * 3, 8))
        .collect();
    let bytes = chunked_tiff((16, 16), None, 7, (8, 3, 2), &strips);
    let want: Vec<u8> = all.iter().map(|v| *v as u8).collect();
    for image in both(&bytes) {
        assert_eq!(raw8(&image, 3), want);
    }

    let tiles: Vec<Vec<u16>> = (0..4).map(|_| pattern(8 * 8 * 3, 8)).collect();
    let chunks: Vec<Vec<u8>> = tiles
        .iter()
        .map(|tile| encode(&spec, 8, 8, 3, tile))
        .collect();
    let bytes = chunked_tiff((16, 16), Some(8), 0, (8, 3, 2), &chunks);
    let mut want = Vec::new();
    for row in 0..16 {
        for tile_x in 0..2 {
            let tile = &tiles[(row / 8) * 2 + tile_x];
            let start = (row % 8) * 8 * 3;
            want.extend(tile[start..start + 24].iter().map(|v| *v as u8));
        }
    }
    for image in both(&bytes) {
        assert_eq!(raw8(&image, 3), want);
    }
}

#[test]
fn a_second_lossless_page_decodes_with_its_neighbours() {
    let spec = Spec::new(8, 1);
    let grey = pattern(16 * 16, 8);
    let first = Page::new(
        2,
        1,
        vec![9, 200],
        &[(258, &[8]), (259, &[1]), (262, &[1]), (277, &[1])],
    );
    let second = Page::new(
        16,
        16,
        encode(&spec, 16, 16, 1, &grey),
        &[(258, &[8]), (259, &[7]), (262, &[1]), (277, &[1])],
    );
    let (_dir, path) = written(&tiff_fixtures::build(&[first, second]).0);
    let mut pages = Vec::new();
    decode_frames(&path, |page| {
        pages.push(page);
        true
    })
    .unwrap();
    assert_eq!(pages.len(), 2);
    let want: Vec<u8> = grey.iter().map(|v| *v as u8).collect();
    assert_eq!(raw8(pages[0].as_ref().unwrap(), 1), [9, 200]);
    assert_eq!(raw8(pages[1].as_ref().unwrap(), 1), want);
}

#[test]
fn a_lossless_page_inspects_with_its_colour_type() {
    let jpeg = encode(&Spec::new(12, 1), 16, 16, 1, &pattern(256, 12));
    let (_dir, path) = written(&grey_page(16, 16, 12, jpeg));
    let summary = inspect_summary(&path, None).unwrap();
    assert_eq!((summary.width, summary.height), (16, 16));
}

#[test]
fn every_image_target_accepts_a_lossless_page() {
    let grey = pattern(16 * 16, 8);
    let bytes = grey_page(16, 16, 8, encode(&Spec::new(8, 1), 16, 16, 1, &grey));
    let image = decode_from_memory(&bytes).unwrap();
    for format in [
        EncodeFormat::Png,
        EncodeFormat::Jpeg,
        EncodeFormat::Bmp,
        EncodeFormat::Tiff,
        EncodeFormat::Webp,
        EncodeFormat::Gif,
        EncodeFormat::Tga,
        EncodeFormat::Pnm,
        EncodeFormat::Qoi,
    ] {
        assert!(
            iqleb_image::encode_to_memory(format, &image, ImageOptions::default()).is_ok(),
            "{format:?}"
        );
    }
}

fn damaged_text(error: ImageError) -> String {
    let text = error.to_string();
    assert!(!text.contains("TIFF variant"), "{text}");
    text
}

#[test]
fn a_damaged_lossless_stream_is_refused_as_damaged() {
    let spec = Spec::new(8, 4);
    let jpeg = encode(&spec, 16, 16, 1, &pattern(256, 8));
    let header = lossless::headers(&spec, 16, 16, 1).len();
    for cut in [2, 10, header - 3, header, header + 10, jpeg.len() - 40] {
        let bytes = grey_page(16, 16, 8, jpeg[..cut].to_vec());
        let (_dir, path) = written(&bytes);
        damaged_text(decode_from_path(&path).unwrap_err());
        damaged_text(decode_from_memory(&bytes).unwrap_err());
    }
    let mut flipped = jpeg.clone();
    let at = header + 3;
    flipped[at..at + 20].fill(0xff);
    let bytes = grey_page(16, 16, 8, flipped);
    damaged_text(decode_from_memory(&bytes).unwrap_err());
}

#[test]
fn a_frame_that_disagrees_with_its_page_is_refused() {
    let jpeg = encode(&Spec::new(8, 4), 16, 16, 1, &pattern(256, 8));
    damaged_text(decode_from_memory(&grey_page(16, 8, 8, jpeg.clone())).unwrap_err());
    damaged_text(decode_from_memory(&rgb_page(16, 16, 8, jpeg)).unwrap_err());
}

#[test]
fn hostile_headers_never_decode() {
    let spec = Spec::new(8, 4);
    let jpeg = encode(&spec, 16, 16, 1, &pattern(256, 8));
    let mutate = |at: usize, value: &[u8]| {
        let mut copy = jpeg.clone();
        copy[at..at + value.len()].copy_from_slice(value);
        copy
    };
    let sof = jpeg
        .windows(2)
        .position(|pair| pair == [0xff, 0xc3])
        .unwrap();
    let sos = jpeg
        .windows(2)
        .position(|pair| pair == [0xff, 0xda])
        .unwrap();
    let cases = [
        mutate(sof + 4, &[1]),
        mutate(sof + 4, &[17]),
        mutate(sof + 5, &[0xff, 0xff]),
        mutate(sof + 7, &[0xff, 0xff]),
        mutate(sof + 9, &[0]),
        mutate(sof + 9, &[5]),
        mutate(sof + 11, &[0x22]),
        mutate(sos + 7, &[0]),
        mutate(sos + 7, &[8]),
        mutate(sos + 9, &[8]),
        mutate(4, &[0xff, 0xff]),
        mutate(11, &[200]),
    ];
    for case in cases {
        let bytes = grey_page(16, 16, 8, case);
        let text = damaged_text(decode_from_memory(&bytes).unwrap_err());
        assert!(!text.is_empty());
    }
}

#[test]
fn an_oversized_claim_is_refused_without_allocating_it() {
    let jpeg = encode(&Spec::new(16, 1), 16, 16, 1, &pattern(256, 16));
    let huge = grey_page(60000, 60000, 16, jpeg);
    let error = decode_from_memory(&huge).unwrap_err();
    assert!(!matches!(error, ImageError::UnsupportedTiffPage { .. }));
    let (_dir, path) = written(&huge);
    let error = decode_from_path(&path).unwrap_err();
    assert!(!matches!(error, ImageError::UnsupportedTiffPage { .. }));
}
