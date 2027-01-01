use crate::common::error_fields::tag;
use crate::common::options::options_for;
use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use iqleb_core::{convert, OutputFormat};
use std::io::Cursor;

fn tiff_with_a_duplicate_width_tag() -> Vec<u8> {
    let image = RgbImage::from_fn(12, 12, |x, y| Rgb([(x * 20) as u8, (y * 20) as u8, 99]));
    let mut bytes = Vec::new();
    DynamicImage::ImageRgb8(image)
        .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Tiff)
        .unwrap();
    let ifd = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
    let count = u16::from_le_bytes([bytes[ifd], bytes[ifd + 1]]) as usize;
    let rows_per_strip = (0..count)
        .map(|index| ifd + 2 + index * 12)
        .find(|at| u16::from_le_bytes([bytes[*at], bytes[*at + 1]]) == 278)
        .unwrap();
    bytes[rows_per_strip..rows_per_strip + 2].copy_from_slice(&256u16.to_le_bytes());
    bytes
}

#[test]
fn a_tiff_directory_that_lists_a_tag_twice_is_refused_in_our_words_and_tagged_image_damaged() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("twice.tif");
    std::fs::write(&input, tiff_with_a_duplicate_width_tag()).unwrap();
    let options = options_for(OutputFormat::Png);
    let error = convert(&input, &dir.path().join("o.png"), &options, |_| {}).unwrap_err();
    assert_eq!(tag(&error).as_deref(), Some("image-damaged"), "{error}");
    assert!(
        error
            .to_string()
            .ends_with("its directory lists tag 256 twice"),
        "{error}"
    );
}
