use super::*;
use crate::encode::jpeg_encoder::encode_jpeg;

#[test]
fn jpeg_round_trips_within_lossy_tolerance() {
    let source = smooth_image(16, 16);
    let decoded = encode_decode(
        EncodeFormat::Jpeg,
        &source,
        ImageOptions::new(90, false).unwrap(),
    );
    assert_eq!((decoded.width(), decoded.height()), (16, 16));
    let (_, _, got) = rgba(&decoded);
    let (_, _, expected) = rgba(&source);
    let max_error = got
        .chunks(4)
        .zip(expected.chunks(4))
        .map(|(got_px, expected_px)| {
            got_px[..3]
                .iter()
                .zip(&expected_px[..3])
                .map(|(a, b)| a.abs_diff(*b))
                .max()
                .unwrap()
        })
        .max()
        .unwrap();
    assert!(
        max_error < 48,
        "quality 90 JPEG drifted by {max_error} per channel on a smooth gradient"
    );
}

fn noisy_image(side: u32) -> DecodedImage {
    let mut state = 0x2545_f491_u32;
    let pixels = (0..side * side * 4)
        .map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        })
        .collect();
    DecodedImage::from_rgba8(side, side, pixels).unwrap()
}

fn jpeg_len_at(image: &DecodedImage, quality: u8) -> u64 {
    encode_to_memory(
        EncodeFormat::Jpeg,
        image,
        ImageOptions::new(quality, false).unwrap(),
    )
    .unwrap()
    .len() as u64
}

fn fit_within(
    image: &DecodedImage,
    limit: u64,
) -> (Result<Option<JpegFit>, ImageError>, Vec<u8>, usize) {
    let probes = std::cell::Cell::new(0);
    let mut out = Cursor::new(Vec::new());
    let result = encode_reporting(
        EncodeFormat::Jpeg,
        image,
        ImageOptions::default().with_max_bytes(Some(limit)).unwrap(),
        &mut out,
        || {
            probes.set(probes.get() + 1);
            false
        },
    );
    (result, out.into_inner(), probes.get())
}

#[test]
fn max_bytes_picks_the_highest_quality_that_fits() {
    let source = noisy_image(64);
    let limit = (jpeg_len_at(&source, 1) + jpeg_len_at(&source, 100)) / 2;
    let (result, bytes, probes) = fit_within(&source, limit);
    let fit = result.unwrap().unwrap();
    assert_eq!(fit.bytes, bytes.len() as u64);
    assert!(fit.bytes <= limit);
    assert!(fit.quality > 1 && fit.quality < 100);
    assert_eq!(bytes, {
        let mut expected = Cursor::new(Vec::new());
        encode_jpeg(&source, fit.quality, &mut expected).unwrap();
        expected.into_inner()
    });
    assert!(jpeg_len_at(&source, fit.quality + 1) > limit);
    assert!(probes <= 7);
    let decoded = decode_from_memory(&bytes).unwrap();
    assert_eq!((decoded.width(), decoded.height()), (64, 64));
}

#[test]
fn max_bytes_above_the_best_quality_size_selects_quality_100() {
    let source = noisy_image(32);
    let limit = jpeg_len_at(&source, 100);
    let (result, _, _) = fit_within(&source, limit);
    assert_eq!(result.unwrap().unwrap().quality, 100);
}

#[test]
fn unattainable_max_bytes_writes_nothing() {
    let source = noisy_image(64);
    let limit = jpeg_len_at(&source, 1) - 1;
    let (result, bytes, _) = fit_within(&source, limit);
    assert!(matches!(
        result,
        Err(ImageError::MaxBytesUnattainable {
            width: 64,
            height: 64,
            ..
        })
    ));
    assert!(bytes.is_empty());
}

#[test]
fn max_bytes_is_cancellable() {
    let source = noisy_image(32);
    let mut out = Cursor::new(Vec::new());
    let result = encode_reporting(
        EncodeFormat::Jpeg,
        &source,
        ImageOptions::default()
            .with_max_bytes(Some(1_000_000))
            .unwrap(),
        &mut out,
        || true,
    );
    assert!(matches!(result, Err(ImageError::EncodeCancelled)));
    assert!(out.into_inner().is_empty());
}

#[test]
fn max_bytes_rejects_incompatible_options() {
    let source = noisy_image(8);
    let sized = ImageOptions::default().with_max_bytes(Some(1000)).unwrap();
    assert!(matches!(
        encode_to_memory(EncodeFormat::Jpeg, &source, sized.with_lossless(true)),
        Err(ImageError::NoLosslessMode { .. })
    ));
    assert!(matches!(
        encode_to_memory(EncodeFormat::Png, &source, sized),
        Err(ImageError::MaxBytesNotJpeg { format: "PNG" })
    ));
    assert!(matches!(
        ImageOptions::default().with_max_bytes(Some(0)),
        Err(ImageError::InvalidMaxBytes)
    ));
}

fn stacked_blocks(colours: &[[u8; 4]]) -> DecodedImage {
    let pixels = colours
        .iter()
        .flat_map(|colour| colour.repeat(64))
        .collect();
    DecodedImage::from_rgba8(8, 8 * colours.len() as u32, pixels).unwrap()
}

fn assert_jpeg_blocks(source: &DecodedImage, expected: &[[u8; 3]]) {
    let decoded = encode_decode(
        EncodeFormat::Jpeg,
        source,
        ImageOptions::new(90, false).unwrap(),
    );
    let (_, _, got) = rgba(&decoded);
    for (block, colour) in expected.iter().enumerate() {
        let pixel = &got[block * 256..][..3];
        assert!(
            pixel
                .iter()
                .zip(colour)
                .all(|(value, target)| value.abs_diff(*target) <= 4),
            "block {block}: got {pixel:?}, expected {colour:?}"
        );
    }
}

#[test]
fn jpeg_flattens_rgba_transparency_onto_white() {
    assert_jpeg_blocks(
        &stacked_blocks(&[[255, 0, 0, 0], [0, 0, 0, 128], [0, 128, 0, 255]]),
        &[[255; 3], [127; 3], [0, 128, 0]],
    );
}

#[test]
fn jpeg_flattens_grey_alpha_onto_white() {
    let samples = [[0u8, 0], [0, 128], [200, 255]]
        .iter()
        .flat_map(|sample| sample.repeat(64))
        .collect();
    let grey_alpha = image::GrayAlphaImage::from_raw(8, 24, samples).unwrap();
    assert_jpeg_blocks(
        &DecodedImage::from_dynamic(image::DynamicImage::ImageLumaA8(grey_alpha)),
        &[[255; 3], [127; 3], [200; 3]],
    );
}

#[test]
fn jpeg_flattens_palette_transparency_onto_white() {
    let png = crate::fixtures::indexed_png(
        8,
        &[[255, 0, 0, 0], [0, 128, 0, 255]],
        &[[0u8; 64], [1; 64]].concat(),
    );
    let source = decode_from_memory(&png).unwrap();
    assert_eq!(source.color_type(), crate::ColorType::Rgba8);
    assert_jpeg_blocks(&source, &[[255; 3], [0, 128, 0]]);
}

#[test]
fn opaque_images_encode_to_the_bare_encoders_jpeg_bytes() {
    let rgba8 = smooth_image(13, 11).inner().clone();
    for source in [
        image::DynamicImage::ImageLuma8(rgba8.to_luma8()),
        image::DynamicImage::ImageLumaA8(rgba8.to_luma_alpha8()),
        image::DynamicImage::ImageRgb8(rgba8.to_rgb8()),
        image::DynamicImage::ImageLumaA16(rgba8.to_luma_alpha16()),
        image::DynamicImage::ImageRgba16(rgba8.to_rgba16()),
        image::DynamicImage::ImageRgba32F(rgba8.to_rgba32f()),
        rgba8,
    ] {
        let mut expected = Vec::new();
        JpegEncoder::new_with_quality(&mut expected, 90)
            .encode_image(&source)
            .unwrap();
        let color = source.color();
        let got = encode_to_memory(
            EncodeFormat::Jpeg,
            &DecodedImage::from_dynamic(source),
            ImageOptions::new(90, false).unwrap(),
        )
        .unwrap();
        assert_eq!(got, expected, "{color:?}");
    }
}
