#[allow(dead_code)]
#[path = "support/icc_fixtures.rs"]
mod icc_fixtures;

use std::io::Cursor;

use icc_fixtures::{profile_of, rgb_profile, tagged_png};
use image::{DynamicImage, ExtendedColorType, ImageFormat};
use iqleb_image::{decode_from_memory, encode_to_memory, EncodeFormat, ImageOptions};

const STRIP_BYTE_COUNTS: u16 = 279;

struct Entry {
    tag: u16,
    field_size: u32,
    count: u32,
    value: u32,
}

fn u16_at(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap())
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn directories(bytes: &[u8]) -> Vec<(u32, Vec<Entry>)> {
    assert_eq!(&bytes[..2], b"II");
    let mut found = Vec::new();
    let mut at = u32_at(bytes, 4);
    while at != 0 {
        let start = at as usize;
        let count = u16_at(bytes, start) as usize;
        let entries = (0..count)
            .map(|i| {
                let entry = start + 2 + 12 * i;
                let field_size = match u16_at(bytes, entry + 2) {
                    1 | 2 | 6 | 7 => 1,
                    3 | 8 => 2,
                    4 | 9 | 11 => 4,
                    _ => 8,
                };
                Entry {
                    tag: u16_at(bytes, entry),
                    field_size,
                    count: u32_at(bytes, entry + 4),
                    value: u32_at(bytes, entry + 8),
                }
            })
            .collect();
        found.push((at, entries));
        at = u32_at(bytes, start + 2 + 12 * count);
    }
    found
}

fn odd_offsets(bytes: &[u8]) -> Vec<String> {
    let mut odd = Vec::new();
    for (at, entries) in directories(bytes) {
        if at % 2 == 1 {
            odd.push(format!("directory@{at}"));
        }
        for entry in entries {
            if entry.field_size * entry.count > 4 && entry.value % 2 == 1 {
                odd.push(format!("tag{}@{}", entry.tag, entry.value));
            }
        }
    }
    odd
}

fn png_of(image: &DynamicImage) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    image.write_to(&mut out, ImageFormat::Png).unwrap();
    out.into_inner()
}

fn tiff_of(png: &[u8]) -> Vec<u8> {
    encode_to_memory(
        EncodeFormat::Tiff,
        &decode_from_memory(png).unwrap(),
        ImageOptions::default(),
    )
    .unwrap()
}

fn images(width: u32, height: u32) -> Vec<(&'static str, DynamicImage)> {
    let pixels = (width * height) as usize;
    let bytes = |channels: usize| -> Vec<u8> {
        (0..pixels * channels).map(|i| (i * 7 + 3) as u8).collect()
    };
    let words = |channels: usize| -> Vec<u16> {
        (0..pixels * channels)
            .map(|i| (i * 1031 + 5) as u16)
            .collect()
    };
    vec![
        (
            "gray8",
            DynamicImage::ImageLuma8(
                image::ImageBuffer::from_raw(width, height, bytes(1)).unwrap(),
            ),
        ),
        (
            "rgb8",
            DynamicImage::ImageRgb8(image::ImageBuffer::from_raw(width, height, bytes(3)).unwrap()),
        ),
        (
            "rgba8",
            DynamicImage::ImageRgba8(
                image::ImageBuffer::from_raw(width, height, bytes(4)).unwrap(),
            ),
        ),
        (
            "gray16",
            DynamicImage::ImageLuma16(
                image::ImageBuffer::from_raw(width, height, words(1)).unwrap(),
            ),
        ),
        (
            "rgb16",
            DynamicImage::ImageRgb16(
                image::ImageBuffer::from_raw(width, height, words(3)).unwrap(),
            ),
        ),
    ]
}

#[test]
fn every_directory_and_out_of_line_value_starts_on_an_even_offset() {
    for width in 1..=7 {
        for height in 1..=7 {
            for (name, image) in images(width, height) {
                let tiff = tiff_of(&png_of(&image));
                assert_eq!(
                    odd_offsets(&tiff),
                    Vec::<String>::new(),
                    "{name} {width}x{height}"
                );
            }
        }
    }
}

#[test]
fn an_odd_length_icc_profile_keeps_the_directory_on_an_even_offset() {
    for length in [129, 130] {
        let mut profile = rgb_profile();
        profile.resize(length, 0);
        profile[..4].copy_from_slice(&(length as u32).to_be_bytes());
        for color in [ExtendedColorType::Rgb8, ExtendedColorType::Rgba8] {
            let tiff = tiff_of(&tagged_png(color, &profile));
            assert_eq!(profile_of(&tiff).as_deref(), Some(&profile[..]));
            assert_eq!(
                odd_offsets(&tiff),
                Vec::<String>::new(),
                "{color:?} {length}"
            );
        }
    }
}

#[test]
fn padding_is_not_counted_in_the_strip_byte_counts() {
    for (name, image) in images(3, 3) {
        let tiff = tiff_of(&png_of(&image));
        let (_, entries) = directories(&tiff).remove(0);
        let counts = entries.iter().find(|e| e.tag == STRIP_BYTE_COUNTS).unwrap();
        assert_eq!(counts.count, 1, "{name}");
        assert_eq!(counts.value as usize, image.as_bytes().len(), "{name}");
    }
}

#[test]
fn the_padded_file_decodes_to_the_same_pixels() {
    for (name, image) in images(3, 3) {
        let decoded =
            image::load_from_memory_with_format(&tiff_of(&png_of(&image)), ImageFormat::Tiff)
                .unwrap();
        assert_eq!(decoded.as_bytes(), image.as_bytes(), "{name}");
    }
}
