#[path = "support/icc_fixtures.rs"]
#[allow(dead_code)]
mod icc_fixtures;
#[path = "support/sample_depth.rs"]
mod sample_depth;

use std::path::{Path, PathBuf};

use image::{DynamicImage, ExtendedColorType, ImageBuffer};
use iqleb_image::{
    decode_from_memory, encode_to_path, verify_encoded, DecodedImage, EncodeFormat, ImageError,
    ImageOptions, VerificationLevel,
};
use sample_depth::patterns16;

fn staged(dir: &Path, format: EncodeFormat, image: &DecodedImage) -> PathBuf {
    let path = dir.join(format!("staged.{}", format.extension()));
    encode_to_path(&path, image, ImageOptions::default()).unwrap();
    std::fs::rename(&path, dir.join("staged.iqleb-tmp")).unwrap();
    dir.join("staged.iqleb-tmp")
}

fn verify(
    format: EncodeFormat,
    expected: &DecodedImage,
    written: &DecodedImage,
) -> Result<VerificationLevel, ImageError> {
    let dir = tempfile::tempdir().unwrap();
    verify_encoded(
        format,
        expected,
        &staged(dir.path(), format, written),
        || false,
    )
}

fn rgba8(width: u32, height: u32) -> DynamicImage {
    let pixels = (0..width * height * 4)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8)
        .collect();
    DynamicImage::ImageRgba8(ImageBuffer::from_raw(width, height, pixels).unwrap())
}

fn with_one_sample_changed(image: &DynamicImage, index: usize) -> DynamicImage {
    let mut image = image.clone();
    match &mut image {
        DynamicImage::ImageRgba8(buffer) => buffer.as_mut()[index] ^= 1,
        DynamicImage::ImageLuma16(buffer) => buffer.as_mut()[index] ^= 1,
        DynamicImage::ImageLumaA16(buffer) => buffer.as_mut()[index] ^= 1,
        DynamicImage::ImageRgb16(buffer) => buffer.as_mut()[index] ^= 1,
        DynamicImage::ImageRgba16(buffer) => buffer.as_mut()[index] ^= 1,
        DynamicImage::ImageLumaA8(buffer) => buffer.as_mut()[index] ^= 1,
        _ => unreachable!(),
    }
    image
}

#[test]
fn an_identical_output_is_sample_exact_for_every_lossless_format() {
    let image = DecodedImage::from_dynamic(rgba8(7, 5));
    for format in [
        EncodeFormat::Png,
        EncodeFormat::Bmp,
        EncodeFormat::Tiff,
        EncodeFormat::Webp,
    ] {
        assert_eq!(
            verify(format, &image, &image).unwrap(),
            VerificationLevel::SampleExact,
            "{format:?}"
        );
    }
}

#[test]
fn one_changed_pixel_in_a_same_size_image_fails_every_lossless_format() {
    let source = rgba8(7, 5);
    let expected = DecodedImage::from_dynamic(source.clone());
    let changed = DecodedImage::from_dynamic(with_one_sample_changed(&source, 4 * (2 * 7 + 3) + 1));
    for format in [
        EncodeFormat::Png,
        EncodeFormat::Bmp,
        EncodeFormat::Tiff,
        EncodeFormat::Webp,
    ] {
        let error = verify(format, &expected, &changed).unwrap_err();
        assert!(
            matches!(
                &error,
                ImageError::VerificationMismatch {
                    level: "sample-exact",
                    ..
                }
            ),
            "{format:?}: {error}"
        );
        assert!(error.to_string().contains("pixel (3, 2)"), "{error}");
    }
}

#[test]
fn sixteen_bit_layouts_are_compared_at_full_depth() {
    for source in patterns16() {
        let expected = DecodedImage::from_dynamic(source.clone());
        assert_eq!(
            verify(EncodeFormat::Png, &expected, &expected).unwrap(),
            VerificationLevel::SampleExact
        );
        let channels = usize::from(source.color().channel_count());
        let changed = DecodedImage::from_dynamic(with_one_sample_changed(
            &source,
            channels * 9 + channels - 1,
        ));
        assert!(
            matches!(
                verify(EncodeFormat::Png, &expected, &changed),
                Err(ImageError::VerificationMismatch { .. })
            ),
            "{:?}",
            source.color()
        );
    }
}

#[test]
fn a_changed_alpha_sample_fails_grayscale_alpha() {
    let source =
        DynamicImage::ImageLumaA8(ImageBuffer::from_raw(3, 1, vec![9, 255, 8, 128, 7, 0]).unwrap());
    let expected = DecodedImage::from_dynamic(source.clone());
    let changed = DecodedImage::from_dynamic(with_one_sample_changed(&source, 3));
    assert_eq!(
        verify(EncodeFormat::Png, &expected, &expected).unwrap(),
        VerificationLevel::SampleExact
    );
    assert!(verify(EncodeFormat::Png, &expected, &changed).is_err());
}

#[test]
fn a_dropped_colour_profile_fails_a_route_that_keeps_it() {
    let profile = icc_fixtures::rgb_profile();
    let tagged =
        decode_from_memory(&icc_fixtures::tagged_png(ExtendedColorType::Rgb8, &profile)).unwrap();
    assert!(tagged.icc_profile().is_some());
    for format in [EncodeFormat::Png, EncodeFormat::Webp, EncodeFormat::Tiff] {
        assert_eq!(
            verify(format, &tagged, &tagged).unwrap(),
            VerificationLevel::SampleExact,
            "{format:?}"
        );
        let (width, height, pixels) = tagged.to_rgba8();
        let stripped = DecodedImage::from_rgba8(width, height, pixels).unwrap();
        assert!(
            matches!(
                verify(format, &tagged, &stripped),
                Err(ImageError::VerificationMismatch { .. })
            ),
            "{format:?}"
        );
    }
}

#[test]
fn lossy_and_quantised_routes_are_only_structurally_verified() {
    let image = DecodedImage::from_dynamic(rgba8(8, 8));
    for format in [EncodeFormat::Jpeg, EncodeFormat::Gif] {
        let changed = DecodedImage::from_dynamic(with_one_sample_changed(&rgba8(8, 8), 5));
        assert_eq!(
            verify(format, &image, &changed).unwrap(),
            VerificationLevel::Structural,
            "{format:?}"
        );
    }
}

#[test]
fn sixteen_bit_input_to_webp_is_only_structurally_verified() {
    let source = DecodedImage::from_dynamic(patterns16()[3].clone());
    assert_eq!(
        verify(EncodeFormat::Webp, &source, &source).unwrap(),
        VerificationLevel::Structural
    );
}

#[test]
fn an_output_of_another_size_fails_before_it_is_decoded() {
    let expected = DecodedImage::from_dynamic(rgba8(8, 8));
    let other = DecodedImage::from_dynamic(rgba8(8, 9));
    for format in [EncodeFormat::Png, EncodeFormat::Jpeg] {
        let error = verify(format, &expected, &other).unwrap_err();
        assert!(error.to_string().contains("8×9"), "{error}");
    }
}

#[test]
fn verification_stops_when_cancelled() {
    let image = DecodedImage::from_dynamic(rgba8(8, 8));
    let dir = tempfile::tempdir().unwrap();
    let path = staged(dir.path(), EncodeFormat::Png, &image);
    assert!(matches!(
        verify_encoded(EncodeFormat::Png, &image, &path, || true),
        Err(ImageError::VerificationCancelled)
    ));
}

#[test]
fn an_output_that_is_not_an_image_fails_to_verify() {
    let image = DecodedImage::from_dynamic(rgba8(8, 8));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("staged.iqleb-tmp");
    std::fs::write(&path, b"not an image").unwrap();
    assert!(verify_encoded(EncodeFormat::Png, &image, &path, || false).is_err());
}
