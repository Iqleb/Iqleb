use crate::common;

use common::write_file;
use image::{DynamicImage, GenericImageView, Rgb, RgbImage, Rgba, RgbaImage};
use iqleb_core::{image_thumbnail, IqlebError, THUMBNAIL_MAX_SIDE};
use std::path::Path;

fn thumbnail_of(path: &Path) -> DynamicImage {
    let bytes = image_thumbnail(path).expect("thumbnail");
    assert_eq!(
        image::guess_format(&bytes).unwrap(),
        image::ImageFormat::Png
    );
    image::load_from_memory(&bytes).unwrap()
}

#[test]
fn a_large_image_shrinks_to_fit_the_bound_keeping_its_aspect_ratio() {
    let dir = tempfile::tempdir().unwrap();
    let wide = dir.path().join("wide.jpg");
    RgbImage::from_pixel(1200, 600, Rgb([10, 120, 200]))
        .save(&wide)
        .unwrap();
    let tall = dir.path().join("tall.png");
    RgbImage::from_pixel(300, 900, Rgb([200, 20, 20]))
        .save(&tall)
        .unwrap();

    assert_eq!(thumbnail_of(&wide).dimensions(), (THUMBNAIL_MAX_SIDE, 256));
    assert_eq!(thumbnail_of(&tall).dimensions(), (171, THUMBNAIL_MAX_SIDE));
}

#[test]
fn a_small_image_is_never_upscaled() {
    let dir = tempfile::tempdir().unwrap();
    let small = dir.path().join("small.bmp");
    RgbImage::from_pixel(64, 40, Rgb([1, 2, 3]))
        .save(&small)
        .unwrap();

    let thumbnail = thumbnail_of(&small);
    assert_eq!(thumbnail.dimensions(), (64, 40));
    assert_eq!(thumbnail.get_pixel(10, 10), Rgba([1, 2, 3, 255]));
}

#[test]
fn transparency_survives_the_thumbnail() {
    let dir = tempfile::tempdir().unwrap();
    let logo = dir.path().join("logo.png");
    RgbaImage::from_fn(1024, 1024, |x, _| {
        Rgba([0, 0, 0, if x < 512 { 0 } else { 255 }])
    })
    .save(&logo)
    .unwrap();

    let thumbnail = thumbnail_of(&logo);
    assert_eq!(
        thumbnail.dimensions(),
        (THUMBNAIL_MAX_SIDE, THUMBNAIL_MAX_SIDE)
    );
    assert!(thumbnail.color().has_alpha());
    assert_eq!(thumbnail.get_pixel(10, 10)[3], 0);
    assert_eq!(thumbnail.get_pixel(500, 10)[3], 255);
}

#[test]
fn an_animation_is_represented_by_its_first_frame() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("anim.gif");
    let mut encoder = image::codecs::gif::GifEncoder::new(std::fs::File::create(&path).unwrap());
    for colour in [[220u8, 30, 30, 255], [30, 220, 30, 255]] {
        let frame = RgbaImage::from_pixel(8, 8, Rgba(colour));
        encoder.encode_frame(image::Frame::new(frame)).unwrap();
    }
    drop(encoder);

    let pixel = thumbnail_of(&path).get_pixel(4, 4);
    assert!(pixel[0] > 200 && pixel[1] < 60, "{pixel:?}");
}

#[test]
fn a_file_outside_the_image_family_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "data.csv", "a\n1\n");

    assert!(matches!(
        image_thumbnail(&csv),
        Err(IqlebError::UnsupportedConversion { .. })
    ));
}

#[test]
fn a_corrupt_image_reports_invalid_data() {
    let dir = tempfile::tempdir().unwrap();
    let broken = write_file(dir.path(), "broken.png", b"\x89PNG\r\n\x1a\nnot really");

    assert!(matches!(
        image_thumbnail(&broken),
        Err(IqlebError::InvalidData { .. })
    ));
}
