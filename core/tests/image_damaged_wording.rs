use crate::common::cut_file::assert_cut_is_seen;
use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use iqleb_core::{convert, inspect, ConvertOptions, IqlebError, OutputFormat};
use std::io::Cursor;
use std::path::Path;

use crate::common::parallel;

const LIBRARY_TEXT: [&str; 17] = [
    "Format error decoding",
    "Error decoding",
    "deflate",
    "Huffman",
    "LZW",
    "ChunkType",
    "Bitstream",
    "Corrupt bitstream",
    "Invalid Chunk header",
    "Unknown filter",
    "Unknown image compression",
    "required tag",
    "inconsistent sizes",
    "no color table",
    "unknown block type",
    "Encountered",
    "Error parsing",
];

const FORMATS: [(ImageFormat, &str); 6] = [
    (ImageFormat::Png, "png"),
    (ImageFormat::Jpeg, "jpg"),
    (ImageFormat::Gif, "gif"),
    (ImageFormat::Bmp, "bmp"),
    (ImageFormat::WebP, "webp"),
    (ImageFormat::Tiff, "tif"),
];

fn encode(format: ImageFormat) -> Vec<u8> {
    let image = RgbImage::from_fn(12, 12, |x, y| Rgb([(x * 20) as u8, (y * 20) as u8, 99]));
    let mut bytes = Vec::new();
    DynamicImage::ImageRgb8(image)
        .write_to(&mut Cursor::new(&mut bytes), format)
        .unwrap();
    bytes
}

fn assert_in_our_words(error: &IqlebError, mutant: &str) {
    let text = error.to_string();
    let fields = format!("{:?}", error.fields());
    for banned in LIBRARY_TEXT {
        assert!(
            !text.contains(banned) && !fields.contains(banned),
            "{mutant}: {text}"
        );
    }
    assert!(!fields.contains("\"foreign\""), "{mutant}: {text} {fields}");
}

fn sweep(dir: &Path, extension: &str, mutants: impl Iterator<Item = (String, Vec<u8>)>) -> usize {
    let mut refused = 0;
    for (label, bytes) in mutants {
        let path = dir.join(format!("m.{extension}"));
        std::fs::write(&path, &bytes).unwrap();
        let output = dir.join("o.png");
        let _ = std::fs::remove_file(&output);
        let options = ConvertOptions {
            to: OutputFormat::Png,
            ..Default::default()
        };
        if let Err(error) = convert(&path, &output, &options, |_| {}) {
            refused += 1;
            assert_in_our_words(&error, &format!("{extension} {label}"));
        }
        if let Err(error) = inspect(&path, None) {
            assert_in_our_words(&error, &format!("{extension} {label} inspect"));
        }
    }
    refused
}

#[test]
fn every_flipped_byte_of_every_image_format_is_refused_in_our_words_or_converts() {
    parallel::for_each(&FORMATS, |&(format, extension)| {
        let dir = tempfile::tempdir().unwrap();
        let bytes = encode(format);
        let flips = (0..bytes.len()).map(|position| {
            let mut mutant = bytes.clone();
            mutant[position] ^= 0xFF;
            (format!("flip {position}"), mutant)
        });
        let refused = sweep(dir.path(), extension, flips);
        assert!(refused > 10, "{extension}: {refused}");
    });
}

#[test]
fn every_truncation_of_every_image_format_is_refused_in_our_words() {
    parallel::for_each(&FORMATS, |&(format, extension)| {
        let dir = tempfile::tempdir().unwrap();
        let bytes = encode(format);
        let mut refused = 0;
        for cut in 0..bytes.len() {
            let piece = std::iter::once((format!("cut {cut}"), bytes[..cut].to_vec()));
            let seen = sweep(dir.path(), extension, piece);
            assert_cut_is_seen(extension, &bytes, cut, seen > 0);
            refused += seen;
        }
        assert!(refused > 10, "{extension}: {refused}");
    });
}

fn refusal_of(extension: &str, bytes: &[u8]) -> IqlebError {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(format!("m.{extension}"));
    std::fs::write(&path, bytes).unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Bmp,
        ..Default::default()
    };
    convert(&path, &dir.path().join("o.bmp"), &options, |_| {}).expect_err("must be refused")
}

fn assert_sentence(error: &IqlebError, kind: &str, sentence: &str) {
    let text = error.to_string();
    assert_eq!(error.kind(), "invalid-data", "{text}");
    assert!(
        text.ends_with(&format!("expected {kind}: {sentence}")),
        "{text}"
    );
    assert!(
        error
            .fields()
            .contains(&("detailTag", "image-damaged".to_string())),
        "{text}"
    );
}

#[test]
fn a_damaged_image_has_one_sentence_per_format_and_a_cut_one_says_so() {
    let png = encode(ImageFormat::Png);
    let mut bad_signature = png.clone();
    bad_signature[1] ^= 0xFF;
    assert_sentence(
        &refusal_of("png", &bad_signature),
        "PNG",
        "the PNG data is damaged",
    );
    assert_sentence(
        &refusal_of("png", &png[..png.len() / 2]),
        "PNG",
        "the file is truncated or empty",
    );
    let jpeg = encode(ImageFormat::Jpeg);
    assert_sentence(
        &refusal_of("jpg", &jpeg[..jpeg.len() / 2]),
        "JPEG",
        "the file is truncated or empty",
    );
    let mut bad_table = jpeg.clone();
    bad_table[0] ^= 0xFF;
    assert_sentence(
        &refusal_of("jpg", &bad_table),
        "JPEG",
        "the JPEG data is damaged",
    );
}

#[test]
fn a_bitmap_declaring_no_pixels_keeps_its_sentence_under_the_damaged_tag() {
    let mut bmp = encode(ImageFormat::Bmp);
    bmp[18..22].copy_from_slice(&0i32.to_le_bytes());
    assert_sentence(
        &refusal_of("bmp", &bmp),
        "BMP",
        "it declares a width of 0 px (0×12)",
    );
}

#[test]
fn a_sentence_iqleb_wrote_about_a_bitmap_is_kept_under_the_damaged_tag() {
    let mut bmp = encode(ImageFormat::Bmp);
    bmp[10..14].copy_from_slice(&10u32.to_le_bytes());
    assert_sentence(
        &refusal_of("bmp", &bmp),
        "BMP",
        "the pixel data starts at byte 10, inside the headers and colour table that end at byte 54",
    );
}
