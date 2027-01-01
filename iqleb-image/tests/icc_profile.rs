#[path = "support/icc_fixtures.rs"]
mod icc_fixtures;

use std::io::Cursor;

use icc_fixtures::{gray_profile, profile_of, rgb_profile, tagged_jpeg, tagged_png, with_exif};
use image::{DynamicImage, ExtendedColorType, ImageEncoder, ImageFormat};
use iqleb_image::{decode_from_memory, encode_to_memory, EncodeFormat, ImageOptions, PngPreset};

const MAX_PROFILE_BYTES: usize = 1024 * 1024;

const CAPABLE: [EncodeFormat; 4] = [
    EncodeFormat::Png,
    EncodeFormat::Jpeg,
    EncodeFormat::Webp,
    EncodeFormat::Tiff,
];

fn convert(input: &[u8], format: EncodeFormat, options: ImageOptions) -> Vec<u8> {
    encode_to_memory(format, &decode_from_memory(input).unwrap(), options).unwrap()
}

fn quality(value: u8) -> ImageOptions {
    ImageOptions::new(value, false).unwrap()
}

fn padded(length: usize) -> Vec<u8> {
    let mut profile = rgb_profile();
    profile.resize(length, 0);
    profile[..4].copy_from_slice(&(length as u32).to_be_bytes());
    profile
}

fn tagged_tiff(profile: &[u8]) -> Vec<u8> {
    let mut tiff = Cursor::new(Vec::new());
    let mut encoder = image::codecs::tiff::TiffEncoder::new(&mut tiff);
    encoder.set_icc_profile(profile.to_vec()).unwrap();
    encoder
        .write_image(&[9; 16 * 16 * 3], 16, 16, ExtendedColorType::Rgb8)
        .unwrap();
    tiff.into_inner()
}

#[test]
fn a_tagged_png_keeps_its_profile_in_every_capable_target() {
    let profile = rgb_profile();
    for color in [ExtendedColorType::Rgb8, ExtendedColorType::Rgba8] {
        let input = tagged_png(color, &profile);
        assert_eq!(profile_of(&input).as_deref(), Some(&profile[..]));
        for format in CAPABLE {
            let output = convert(&input, format, ImageOptions::default());
            assert_eq!(
                profile_of(&output).as_deref(),
                Some(&profile[..]),
                "{color:?} -> {format:?}"
            );
        }
        let best = ImageOptions::default().with_png_preset(Some(PngPreset::Best));
        let output = convert(&input, EncodeFormat::Png, best);
        assert_eq!(profile_of(&output).as_deref(), Some(&profile[..]));
    }
}

#[test]
fn a_tagged_jpeg_keeps_its_profile_in_every_capable_target() {
    let profile = rgb_profile();
    let input = tagged_jpeg(&profile);
    assert_eq!(profile_of(&input).as_deref(), Some(&profile[..]));
    for (format, options) in [
        (EncodeFormat::Png, ImageOptions::default()),
        (EncodeFormat::Jpeg, ImageOptions::default()),
        (EncodeFormat::Jpeg, quality(80)),
        (EncodeFormat::Webp, ImageOptions::default()),
        (EncodeFormat::Tiff, ImageOptions::default()),
    ] {
        let output = convert(&input, format, options);
        assert_eq!(
            profile_of(&output).as_deref(),
            Some(&profile[..]),
            "{format:?}"
        );
    }
}

#[test]
fn strip_metadata_removes_exif_and_keeps_the_profile() {
    let profile = rgb_profile();
    let input = with_exif(&tagged_jpeg(&profile));
    assert!(input.windows(6).any(|w| w == b"Exif\0\0"));
    let options = ImageOptions::default().with_strip_metadata(true);
    for format in CAPABLE {
        let output = convert(&input, format, options);
        assert!(!output.windows(4).any(|w| w == b"Exif"), "{format:?}");
        assert_eq!(
            profile_of(&output).as_deref(),
            Some(&profile[..]),
            "{format:?}"
        );
    }
}

#[test]
fn a_profile_only_travels_to_an_output_of_the_same_colour_model() {
    let (rgb, gray) = (rgb_profile(), gray_profile());
    let grey_input = tagged_png(ExtendedColorType::L8, &gray);
    for format in [EncodeFormat::Png, EncodeFormat::Tiff] {
        let output = convert(&grey_input, format, ImageOptions::default());
        assert_eq!(
            profile_of(&output).as_deref(),
            Some(&gray[..]),
            "{format:?}"
        );
    }
    for format in [EncodeFormat::Jpeg, EncodeFormat::Webp] {
        let output = convert(&grey_input, format, ImageOptions::default());
        assert_eq!(profile_of(&output), None, "{format:?}");
    }
    let mismatched = [
        tagged_png(ExtendedColorType::L8, &rgb),
        tagged_png(ExtendedColorType::Rgb8, &gray),
    ];
    for input in mismatched {
        for format in CAPABLE {
            let output = convert(&input, format, ImageOptions::default());
            assert_eq!(profile_of(&output), None, "{format:?}");
        }
    }
}

#[test]
fn a_profile_past_one_mebibyte_is_dropped_and_one_at_the_limit_is_kept() {
    let at_limit = padded(MAX_PROFILE_BYTES);
    let kept = convert(
        &tagged_png(ExtendedColorType::Rgb8, &at_limit),
        EncodeFormat::Tiff,
        ImageOptions::default(),
    );
    assert_eq!(profile_of(&kept).as_deref(), Some(&at_limit[..]));

    let over = padded(MAX_PROFILE_BYTES + 1);
    let input = tagged_png(ExtendedColorType::Rgb8, &over);
    assert_eq!(profile_of(&input).as_deref(), Some(&over[..]));
    for format in CAPABLE {
        let output = convert(&input, format, ImageOptions::default());
        assert_eq!(profile_of(&output), None, "{format:?}");
    }
}

#[test]
fn a_tagged_tiff_keeps_its_profile_in_every_capable_target() {
    let profile = rgb_profile();
    let input = tagged_tiff(&profile);
    assert_eq!(profile_of(&input).as_deref(), Some(&profile[..]));
    for format in CAPABLE {
        let output = convert(&input, format, ImageOptions::default());
        assert_eq!(
            profile_of(&output).as_deref(),
            Some(&profile[..]),
            "{format:?}"
        );
    }
}

#[test]
fn untagged_png_keeps_the_image_crate_default_bytes() {
    let pixels: Vec<u8> = (0..16 * 16 * 4).map(|i| (i * 3) as u8).collect();
    let rgba = image::RgbaImage::from_raw(16, 16, pixels).unwrap();
    let images = [
        DynamicImage::ImageRgba8(rgba.clone()),
        DynamicImage::ImageRgb8(DynamicImage::ImageRgba8(rgba.clone()).to_rgb8()),
        DynamicImage::ImageLuma8(DynamicImage::ImageRgba8(rgba.clone()).to_luma8()),
        DynamicImage::ImageLumaA8(DynamicImage::ImageRgba8(rgba.clone()).to_luma_alpha8()),
        DynamicImage::ImageRgba16(DynamicImage::ImageRgba8(rgba).to_rgba16()),
    ];
    for source in images {
        let decoded = iqleb_image::DecodedImage::from_dynamic(source.clone());
        let mut expected = Cursor::new(Vec::new());
        source.write_to(&mut expected, ImageFormat::Png).unwrap();
        let actual =
            encode_to_memory(EncodeFormat::Png, &decoded, ImageOptions::default()).unwrap();
        assert_eq!(actual, expected.into_inner(), "{:?}", source.color());
    }
}

#[test]
fn the_image_crate_limited_tiff_decoder_still_drops_the_profile_the_tiff_crate_reads() {
    let profile = rgb_profile();
    let bytes = tagged_tiff(&profile);

    let mut limited = image::codecs::tiff::TiffDecoder::new(Cursor::new(&bytes)).unwrap();
    image::ImageDecoder::set_limits(&mut limited, image::Limits::default()).unwrap();
    assert_eq!(
        image::ImageDecoder::icc_profile(&mut limited).unwrap(),
        None
    );

    let mut raw = tiff::decoder::Decoder::new(Cursor::new(&bytes)).unwrap();
    assert_eq!(
        raw.get_tag_u8_vec(tiff::tags::Tag::IccProfile).unwrap(),
        profile
    );
}
