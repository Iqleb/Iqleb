use std::io::Cursor;

use super::*;
use crate::fixtures::{jpeg_with_tiff, png_chunk, png_declaring};

fn plain_jpeg() -> Vec<u8> {
    let image = image::RgbImage::from_pixel(4, 3, image::Rgb([10, 20, 30]));
    let mut bytes = Vec::new();
    image::DynamicImage::ImageRgb8(image)
        .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Jpeg)
        .unwrap();
    bytes
}

fn with_jfif(jpeg: &[u8], units: u8, x: u16, y: u16) -> Vec<u8> {
    let mut segment = b"JFIF\0\x01\x02".to_vec();
    segment.push(units);
    segment.extend(x.to_be_bytes());
    segment.extend(y.to_be_bytes());
    segment.extend([0, 0]);
    let mut out = jpeg[..2].to_vec();
    out.extend([0xFF, 0xE0]);
    out.extend(((segment.len() + 2) as u16).to_be_bytes());
    out.extend(segment);
    out.extend(&jpeg[2..]);
    out
}

fn exif_resolution(x: (u32, u32), y: (u32, u32), unit: Option<u16>) -> Vec<u8> {
    let entries = 2 + u16::from(unit.is_some());
    let data = 8 + 2 + usize::from(entries) * 12 + 4;
    let mut tiff = b"II*\0".to_vec();
    tiff.extend(8u32.to_le_bytes());
    tiff.extend(entries.to_le_bytes());
    for (tag, offset) in [(0x011Au16, data), (0x011B, data + 8)] {
        tiff.extend(tag.to_le_bytes());
        tiff.extend(5u16.to_le_bytes());
        tiff.extend(1u32.to_le_bytes());
        tiff.extend((offset as u32).to_le_bytes());
    }
    if let Some(unit) = unit {
        tiff.extend(0x0128u16.to_le_bytes());
        tiff.extend(3u16.to_le_bytes());
        tiff.extend(1u32.to_le_bytes());
        tiff.extend(unit.to_le_bytes());
        tiff.extend([0, 0]);
    }
    tiff.extend(0u32.to_le_bytes());
    for (numerator, denominator) in [x, y] {
        tiff.extend(numerator.to_le_bytes());
        tiff.extend(denominator.to_le_bytes());
    }
    tiff
}

fn png_with_phys(x: u32, y: u32, unit: u8) -> Vec<u8> {
    let png = png_declaring(2, 2);
    let mut data = x.to_be_bytes().to_vec();
    data.extend(y.to_be_bytes());
    data.push(unit);
    let mut out = png[..33].to_vec();
    out.extend(png_chunk(b"pHYs", &data));
    out.extend(&png[33..]);
    out
}

fn approx(found: Option<Resolution>, x: f64, y: f64) {
    let found = found.expect("a resolution");
    assert!((found.x - x).abs() < 1e-6, "{found:?} vs {x}");
    assert!((found.y - y).abs() < 1e-6, "{found:?} vs {y}");
}

#[test]
fn png_phys_in_metres_reads_as_dots_per_inch() {
    approx(
        png(&mut Cursor::new(png_with_phys(11_811, 3_937, 1))),
        299.9994,
        99.9998,
    );
    assert_eq!(
        png(&mut Cursor::new(png_with_phys(11_811, 11_811, 0))),
        None
    );
    assert_eq!(png(&mut Cursor::new(png_with_phys(0, 11_811, 1))), None);
    assert_eq!(png(&mut Cursor::new(png_declaring(2, 2))), None);
}

#[test]
fn jpeg_jfif_density_wins_over_exif_and_units_decide_validity() {
    let plain = plain_jpeg();
    approx(
        jpeg(&mut Cursor::new(with_jfif(&plain, 1, 300, 150))),
        300.0,
        150.0,
    );
    approx(
        jpeg(&mut Cursor::new(with_jfif(&plain, 2, 100, 100))),
        254.0,
        254.0,
    );
    let both = with_jfif(
        &jpeg_with_tiff(&plain, &exif_resolution((72, 1), (72, 1), Some(2))),
        1,
        300,
        300,
    );
    approx(jpeg(&mut Cursor::new(both)), 300.0, 300.0);
    let aspect_only = with_jfif(
        &jpeg_with_tiff(&plain, &exif_resolution((72, 1), (72, 1), None)),
        0,
        1,
        1,
    );
    approx(jpeg(&mut Cursor::new(aspect_only)), 72.0, 72.0);
}

#[test]
fn jpeg_exif_resolution_follows_its_unit_and_rejects_bad_rationals() {
    let plain = plain_jpeg();
    let read = |tiff: Vec<u8>| jpeg(&mut Cursor::new(jpeg_with_tiff(&plain, &tiff)));
    approx(
        read(exif_resolution((600, 2), (300, 1), None)),
        300.0,
        300.0,
    );
    approx(
        read(exif_resolution((118, 1), (118, 1), Some(3))),
        299.72,
        299.72,
    );
    assert_eq!(read(exif_resolution((72, 1), (72, 1), Some(1))), None);
    assert_eq!(read(exif_resolution((72, 0), (72, 1), Some(2))), None);
    assert_eq!(read(exif_resolution((0, 1), (72, 1), Some(2))), None);
    assert_eq!(jpeg(&mut Cursor::new(plain_jpeg())), None);
}

#[test]
fn bmp_pixels_per_metre_read_as_dots_per_inch() {
    let image = image::RgbImage::from_pixel(2, 2, image::Rgb([1, 2, 3]));
    let mut bytes = Vec::new();
    image::DynamicImage::ImageRgb8(image)
        .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Bmp)
        .unwrap();
    bytes[38..42].copy_from_slice(&3_780i32.to_le_bytes());
    bytes[42..46].copy_from_slice(&7_559i32.to_le_bytes());
    approx(bmp(&mut Cursor::new(bytes.clone())), 96.012, 191.9986);
    bytes[38..42].copy_from_slice(&0i32.to_le_bytes());
    assert_eq!(bmp(&mut Cursor::new(bytes.clone())), None);
    bytes[38..42].copy_from_slice(&(-3_780i32).to_le_bytes());
    assert_eq!(bmp(&mut Cursor::new(bytes)), None);
}

#[test]
fn webp_and_gif_carry_no_resolution() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["a.webp", "a.gif"] {
        let path = dir.path().join(name);
        image::RgbaImage::from_pixel(2, 2, image::Rgba([1, 2, 3, 255]))
            .save(&path)
            .unwrap();
        assert_eq!(read_resolution(&path, 0), None, "{name}");
    }
}
