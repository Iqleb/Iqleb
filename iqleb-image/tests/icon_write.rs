#[path = "support/icon_fixtures.rs"]
mod fixtures;

use fixtures::*;
use image::{DynamicImage, ImageBuffer};
use iqleb_image::{
    check_target_dimensions, decode_frame, decode_frames, encode_icon_set, encode_to_memory,
    encode_to_path, frame_count, verify_encoded, ColorType, DecodedImage, EncodeFormat, ImageError,
    ImageOptions, VerificationLevel,
};

const ICON_FORMATS: [EncodeFormat; 2] = [EncodeFormat::Ico, EncodeFormat::Icns];

fn square(side: u32) -> DecodedImage {
    rgba_image(side, side, &gradient(side, side))
}

fn held(format: EncodeFormat, bytes: &[u8]) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(format!("held.{}", format.extension()));
    std::fs::write(&path, bytes).unwrap();
    (dir, path)
}

fn set(format: EncodeFormat, sides: &[u32]) -> Vec<u8> {
    let images: Vec<DecodedImage> = sides.iter().map(|&side| square(side)).collect();
    let mut bytes = Vec::new();
    encode_icon_set(format, &images.iter().collect::<Vec<_>>(), &mut bytes).unwrap();
    bytes
}

#[test]
fn a_256_pixel_image_becomes_a_one_image_icon_with_exact_pixels() {
    for format in ICON_FORMATS {
        let source = square(256);
        let bytes = encode_to_memory(format, &source, ImageOptions::default()).unwrap();
        let (_dir, path) = held(format, &bytes);
        assert_eq!(frame_count(&path).unwrap(), 1, "{format}");
        let back = decode_frame(&path, 0).unwrap();
        assert_eq!(back.to_rgba8(), source.to_rgba8(), "{format}");
    }
}

#[test]
fn the_ico_header_and_directory_describe_one_png_entry() {
    let bytes = encode_to_memory(EncodeFormat::Ico, &square(256), ImageOptions::default()).unwrap();
    assert_eq!(&bytes[..6], &[0, 0, 1, 0, 1, 0]);
    assert_eq!(&bytes[6..8], &[0, 0]);
    assert_eq!(u16::from_le_bytes([bytes[10], bytes[11]]), 1);
    assert_eq!(u16::from_le_bytes([bytes[12], bytes[13]]), 32);
    assert_eq!(
        u32::from_le_bytes(bytes[14..18].try_into().unwrap()) as usize,
        bytes.len() - 22
    );
    assert_eq!(u32::from_le_bytes(bytes[18..22].try_into().unwrap()), 22);
    assert_eq!(&bytes[22..30], b"\x89PNG\r\n\x1a\n");
}

#[test]
fn the_icns_container_names_each_size_with_its_type_code() {
    let cases = [
        (16u32, b"icp4"),
        (32, b"icp5"),
        (64, b"icp6"),
        (128, b"ic07"),
        (256, b"ic08"),
        (512, b"ic09"),
        (1024, b"ic10"),
    ];
    for (side, tag) in cases {
        let bytes =
            encode_to_memory(EncodeFormat::Icns, &square(side), ImageOptions::default()).unwrap();
        assert_eq!(&bytes[..4], b"icns");
        assert_eq!(
            u32::from_be_bytes(bytes[4..8].try_into().unwrap()) as usize,
            bytes.len()
        );
        assert_eq!(&bytes[8..12], tag, "{side}");
        assert_eq!(
            u32::from_be_bytes(bytes[12..16].try_into().unwrap()) as usize,
            bytes.len() - 8
        );
    }
}

#[test]
fn a_300_pixel_image_is_refused_with_the_allowed_sizes() {
    for format in ICON_FORMATS {
        let error = encode_to_memory(format, &square(300), ImageOptions::default()).unwrap_err();
        assert!(
            matches!(
                error,
                ImageError::IconSizeNotAllowed {
                    width: 300,
                    height: 300,
                    ..
                }
            ),
            "{format}"
        );
        let text = error.to_string();
        assert!(text.contains("300×300 px"), "{text}");
        assert!(text.contains("doesn't resize"), "{text}");
        assert!(check_target_dimensions(format, 300, 300).is_err());
    }
    let ico = check_target_dimensions(EncodeFormat::Ico, 300, 300)
        .unwrap_err()
        .to_string();
    assert!(
        ico.contains("1 to 256 px wide and 1 to 256 px tall"),
        "{ico}"
    );
    let icns = check_target_dimensions(EncodeFormat::Icns, 300, 300)
        .unwrap_err()
        .to_string();
    assert!(
        icns.contains("16×16, 32×32, 64×64, 128×128, 256×256, 512×512 and 1024×1024 px"),
        "{icns}"
    );
}

#[test]
fn ico_takes_any_size_up_to_256_and_icns_only_the_square_ones() {
    let wide = rgba_image(200, 40, &gradient(200, 40));
    let bytes = encode_to_memory(EncodeFormat::Ico, &wide, ImageOptions::default()).unwrap();
    let (_dir, path) = held(EncodeFormat::Ico, &bytes);
    assert_eq!(decode_frame(&path, 0).unwrap().to_rgba8(), wide.to_rgba8());
    for (width, height) in [(200, 40), (24, 24), (257, 257), (1, 300)] {
        let image = rgba_image(width, height, &gradient(width, height));
        assert!(matches!(
            encode_to_memory(EncodeFormat::Icns, &image, ImageOptions::default()),
            Err(ImageError::IconSizeNotAllowed { .. })
        ));
    }
    assert!(check_target_dimensions(EncodeFormat::Ico, 256, 256).is_ok());
    assert!(check_target_dimensions(EncodeFormat::Ico, 257, 1).is_err());
    assert!(check_target_dimensions(EncodeFormat::Ico, 0, 16).is_err());
    assert!(check_target_dimensions(EncodeFormat::Icns, 1024, 1024).is_ok());
}

#[test]
fn three_sizes_combine_into_one_icon_stored_in_ascending_order() {
    for format in ICON_FORMATS {
        let bytes = set(format, &[64, 16, 32]);
        let (_dir, path) = held(format, &bytes);
        assert_eq!(frame_count(&path).unwrap(), 3, "{format}");
        let mut sides = Vec::new();
        decode_frames(&path, |frame| {
            let image = frame.unwrap();
            assert_eq!(image.to_rgba8(), square(image.width()).to_rgba8());
            sides.push(image.width());
            true
        })
        .unwrap();
        assert_eq!(sides, vec![16, 32, 64], "{format}");
    }
    let icns = set(EncodeFormat::Icns, &[64, 16, 32]);
    let tags: Vec<&[u8]> = {
        let mut at = 8;
        let mut found = Vec::new();
        while at < icns.len() {
            found.push(&icns[at..at + 4]);
            at += u32::from_be_bytes(icns[at + 4..at + 8].try_into().unwrap()) as usize;
        }
        found
    };
    assert_eq!(tags, vec![&b"icp4"[..], b"icp5", b"icp6"]);
}

#[test]
fn every_combined_image_is_checked_against_the_size_rule() {
    for format in ICON_FORMATS {
        let images = [square(16), square(300)];
        let mut sink = Vec::new();
        let error =
            encode_icon_set(format, &images.iter().collect::<Vec<_>>(), &mut sink).unwrap_err();
        assert!(
            matches!(error, ImageError::IconSizeNotAllowed { width: 300, .. }),
            "{format}"
        );
        assert!(sink.is_empty(), "{format}");
    }
}

#[test]
fn two_images_of_one_size_are_refused() {
    for format in ICON_FORMATS {
        let images = [square(32), square(16), square(32)];
        let mut sink = Vec::new();
        let error =
            encode_icon_set(format, &images.iter().collect::<Vec<_>>(), &mut sink).unwrap_err();
        assert!(
            matches!(
                error,
                ImageError::IconSizeRepeated {
                    width: 32,
                    height: 32,
                    ..
                }
            ),
            "{format}: {error}"
        );
        assert!(sink.is_empty());
    }
}

#[test]
fn an_icon_set_larger_than_the_entry_limit_is_refused_before_any_encoding() {
    let tiny = rgba_image(1, 1, &[[1, 2, 3, 4]]);
    let images: Vec<&DecodedImage> = std::iter::repeat_n(&tiny, 1025).collect();
    let mut sink = Vec::new();
    assert!(matches!(
        encode_icon_set(EncodeFormat::Ico, &images, &mut sink),
        Err(ImageError::IconTooManyImages {
            count: 1025,
            limit: 1024,
            ..
        })
    ));
    assert!(sink.is_empty());
}

#[test]
fn colour_depth_and_alpha_follow_the_source() {
    let sources = [
        DynamicImage::ImageLuma8(
            ImageBuffer::from_raw(16, 16, (0..256).map(|i| i as u8).collect()).unwrap(),
        ),
        DynamicImage::ImageLumaA8(
            ImageBuffer::from_raw(16, 16, (0..512).map(|i| (i * 3) as u8).collect()).unwrap(),
        ),
        DynamicImage::ImageRgb8(
            ImageBuffer::from_raw(16, 16, (0..768).map(|i| (i * 5) as u8).collect()).unwrap(),
        ),
        DynamicImage::ImageRgba16(
            ImageBuffer::from_raw(16, 16, (0..1024).map(|i| (i * 211) as u16).collect()).unwrap(),
        ),
    ];
    for format in ICON_FORMATS {
        for source in &sources {
            let image = DecodedImage::from_dynamic(source.clone());
            let bytes =
                encode_to_memory(format, &image, ImageOptions::default().with_lossless(true))
                    .unwrap();
            let (_dir, path) = held(format, &bytes);
            let back = decode_frame(&path, 0).unwrap();
            assert_eq!(
                back.color_type(),
                image.color_type(),
                "{format} {:?}",
                image.color_type()
            );
            assert_eq!(back.to_rgba8(), image.to_rgba8());
        }
    }
    assert_eq!(
        decode_frame(
            &held(
                EncodeFormat::Ico,
                &encode_to_memory(
                    EncodeFormat::Ico,
                    &DecodedImage::from_dynamic(sources[3].clone()),
                    ImageOptions::default()
                )
                .unwrap()
            )
            .1,
            0
        )
        .unwrap()
        .color_type(),
        ColorType::Rgba16
    );
}

#[test]
fn a_written_icon_verifies_sample_exactly() {
    for format in ICON_FORMATS {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(format!("out.{}", format.extension()));
        let image = square(128);
        encode_to_path(&path, &image, ImageOptions::default()).unwrap();
        assert_eq!(
            verify_encoded(format, &image, &path, || false).unwrap(),
            VerificationLevel::SampleExact
        );
    }
}
