use crate::{decode_from_memory, decode_from_path, read_header_from_memory, ImageError};
use image::codecs::jpeg::JpegEncoder;
use image::ExtendedColorType;

const PROGRESSIVE: &[u8] = include_bytes!("../../tests/support/progressive.jpg");

fn baseline(side: u32) -> Vec<u8> {
    let pixels: Vec<u8> = (0..side * side * 3)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8)
        .collect();
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, 90)
        .encode(&pixels, side, side, ExtendedColorType::Rgb8)
        .unwrap();
    jpeg
}

fn with_exif_thumbnail(jpeg: &[u8], thumbnail: &[u8]) -> Vec<u8> {
    let payload = [b"Exif\0\0".as_slice(), thumbnail].concat();
    [
        &jpeg[..2],
        &[0xff, 0xe1],
        &((payload.len() + 2) as u16).to_be_bytes(),
        &payload,
        &jpeg[2..],
    ]
    .concat()
}

fn assert_truncated(bytes: &[u8]) {
    let err = decode_from_memory(bytes).unwrap_err();
    assert!(matches!(err, ImageError::InvalidImageData { .. }), "{err}");
    assert!(err.to_string().contains("file is truncated"), "{err}");
}

#[test]
fn a_baseline_jpeg_cut_in_half_is_refused_as_truncated() {
    let jpeg = baseline(64);
    assert_truncated(&jpeg[..jpeg.len() / 2]);
    assert_truncated(&jpeg[..jpeg.len() - 2]);
}

#[test]
fn a_progressive_jpeg_cut_before_its_last_scan_is_refused_as_truncated() {
    assert!(decode_from_memory(PROGRESSIVE).is_ok());
    assert_truncated(&PROGRESSIVE[..PROGRESSIVE.len() / 2]);
    assert_truncated(&PROGRESSIVE[..PROGRESSIVE.len() - 2]);
}

#[test]
fn a_tiny_jpeg_whose_sof_claims_a_huge_canvas_is_refused_before_decoding() {
    let mut jpeg = baseline(8);
    let sof = jpeg.windows(2).position(|m| m == [0xff, 0xc0]).unwrap();
    jpeg[sof + 5..sof + 9].copy_from_slice(&[0x2a, 0xf8, 0x2a, 0xf8]);
    let cut = jpeg.len() - 2;
    assert_truncated(&jpeg[..cut]);
    assert_eq!(read_header_from_memory(&jpeg[..cut]).unwrap().width, 11_000);
}

#[test]
fn an_intact_jpeg_decodes_with_or_without_bytes_after_its_eoi() {
    let jpeg = baseline(64);
    assert!(decode_from_memory(&jpeg).is_ok());
    let padded = [jpeg.as_slice(), &[0xff, 0xd9, 0, 0xff, 7].repeat(40)].concat();
    assert!(decode_from_memory(&padded).is_ok());
}

#[test]
fn an_embedded_thumbnails_eoi_does_not_complete_a_cut_jpeg() {
    let thumbnail = baseline(8);
    let jpeg = with_exif_thumbnail(&baseline(64), &thumbnail);
    assert!(decode_from_memory(&jpeg).is_ok());
    assert_truncated(&jpeg[..jpeg.len() / 2]);
    assert_truncated(&jpeg[..jpeg.len() - 2]);
}

#[test]
fn a_cut_jpeg_on_disk_is_refused_naming_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cut.jpg");
    let jpeg = baseline(64);
    std::fs::write(&path, &jpeg[..jpeg.len() / 2]).unwrap();
    let err = decode_from_path(&path).unwrap_err();
    assert!(matches!(err, ImageError::InvalidImage { .. }), "{err}");
    assert!(err.to_string().contains("cut.jpg"), "{err}");
    assert!(err.to_string().contains("file is truncated"), "{err}");
}
