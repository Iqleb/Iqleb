#[path = "support/sample_depth.rs"]
mod sample_depth;

use std::io::Cursor;

use image::{ColorType, DynamicImage, ImageBuffer};
use iqleb_image::{
    decode_from_memory, encode, encode_to_memory, encode_to_path, DecodedImage, EncodeFormat,
    ImageError, ImageOptions, PngPreset,
};
use sample_depth::patterns16;

#[test]
fn lossless_rejects_16_bit_samples_before_writing() {
    for source in patterns16() {
        for format in [EncodeFormat::Bmp, EncodeFormat::Webp] {
            let mut writer = Cursor::new(b"sentinel".to_vec());
            let result = encode(
                format,
                &DecodedImage::from_dynamic(source.clone()),
                ImageOptions::default().with_lossless(true),
                &mut writer,
            );
            assert!(
                matches!(result, Err(ImageError::LosslessColorUnsupported { format: name, color }) if name == format.label() && color == source.color())
            );
            assert_eq!(writer.into_inner(), b"sentinel");
        }
    }
}

#[test]
fn lossless_refusal_preserves_existing_and_absent_paths() {
    let dir = tempfile::tempdir().unwrap();
    for source in patterns16() {
        let source = DecodedImage::from_dynamic(source);
        for format in [
            EncodeFormat::Bmp,
            EncodeFormat::Webp,
            EncodeFormat::Jpeg,
            EncodeFormat::Gif,
        ] {
            for existing in [false, true] {
                let path = dir.path().join(format!("out.{}", format.extension()));
                if existing {
                    std::fs::write(&path, b"sentinel").unwrap();
                }
                let result =
                    encode_to_path(&path, &source, ImageOptions::default().with_lossless(true));
                assert!(result.is_err(), "{format:?} accepted 16-bit input");
                if existing {
                    assert_eq!(std::fs::read(&path).unwrap(), b"sentinel");
                    std::fs::remove_file(path).unwrap();
                } else {
                    assert!(!path.exists());
                }
            }
        }
    }
}

#[test]
fn lossless_rejects_bmp_grayscale_alpha() {
    let source = DecodedImage::from_dynamic(DynamicImage::ImageLumaA8(
        ImageBuffer::from_raw(3, 1, vec![0, 255, 128, 127, 255, 0]).unwrap(),
    ));
    assert!(matches!(
        encode_to_memory(
            EncodeFormat::Bmp,
            &source,
            ImageOptions::default().with_lossless(true),
        ),
        Err(ImageError::LosslessColorUnsupported {
            format: "BMP",
            color: ColorType::La8
        })
    ));
}

#[test]
fn lossless_png_and_tiff_preserve_native_16_bit_samples() {
    for source in patterns16() {
        let decoded = DecodedImage::from_dynamic(source.clone());
        for format in [EncodeFormat::Png, EncodeFormat::Tiff] {
            if format == EncodeFormat::Tiff && source.color() == ColorType::La16 {
                continue;
            }
            for preset in [
                None,
                Some(PngPreset::Default),
                Some(PngPreset::Fast),
                Some(PngPreset::Best),
            ] {
                let bytes = encode_to_memory(
                    format,
                    &decoded,
                    ImageOptions::default()
                        .with_lossless(true)
                        .with_png_preset(preset),
                )
                .unwrap();
                let actual = image::load_from_memory(&bytes).unwrap();
                assert_eq!(actual.color(), source.color(), "{format:?} {preset:?}");
                assert_eq!(
                    actual.as_bytes(),
                    source.as_bytes(),
                    "{format:?} {preset:?}"
                );
            }
        }
    }
}

#[test]
fn ordinary_8_bit_samples_remain_lossless() {
    for pattern in patterns16() {
        let source = match pattern.color() {
            ColorType::L16 => DynamicImage::ImageLuma8(pattern.to_luma8()),
            ColorType::La16 => DynamicImage::ImageLumaA8(pattern.to_luma_alpha8()),
            ColorType::Rgb16 => DynamicImage::ImageRgb8(pattern.to_rgb8()),
            ColorType::Rgba16 => DynamicImage::ImageRgba8(pattern.to_rgba8()),
            _ => unreachable!(),
        };
        for format in [
            EncodeFormat::Png,
            EncodeFormat::Bmp,
            EncodeFormat::Tiff,
            EncodeFormat::Webp,
        ] {
            if source.color() == ColorType::La8
                && matches!(format, EncodeFormat::Bmp | EncodeFormat::Tiff)
            {
                continue;
            }
            let bytes = encode_to_memory(
                format,
                &DecodedImage::from_dynamic(source.clone()),
                ImageOptions::default().with_lossless(true),
            )
            .unwrap();
            assert_eq!(
                decode_from_memory(&bytes).unwrap().to_rgba8().2,
                source.to_rgba8().into_raw(),
                "{format:?} {:?}",
                source.color()
            );
        }
    }
}

#[test]
fn depth_reduction_remains_available_without_lossless() {
    for source in patterns16() {
        for format in [EncodeFormat::Bmp, EncodeFormat::Webp] {
            let bytes = encode_to_memory(
                format,
                &DecodedImage::from_dynamic(source.clone()),
                ImageOptions::default(),
            )
            .unwrap();
            let color = image::load_from_memory(&bytes).unwrap().color();
            assert_eq!(color.bits_per_pixel() / u16::from(color.channel_count()), 8);
        }
    }
}

#[test]
fn lossless_rejects_unsupported_tiff_grayscale_alpha_before_writing() {
    let source = patterns16()[1].clone();
    for source in [DynamicImage::ImageLumaA8(source.to_luma_alpha8()), source] {
        let mut writer = Cursor::new(b"sentinel".to_vec());
        let result = encode(
            EncodeFormat::Tiff,
            &DecodedImage::from_dynamic(source.clone()),
            ImageOptions::default().with_lossless(true),
            &mut writer,
        );
        assert!(
            matches!(result, Err(ImageError::LosslessColorUnsupported { format: "TIFF", color }) if color == source.color())
        );
        assert_eq!(writer.into_inner(), b"sentinel");
    }
}

#[test]
fn float_samples_are_lossless_only_for_tiff() {
    let sources = [
        DynamicImage::ImageRgb32F(
            ImageBuffer::from_raw(2, 1, vec![-0.5, 0.0, 0.25, 1.0, 1.5, 256.5]).unwrap(),
        ),
        DynamicImage::ImageRgba32F(
            ImageBuffer::from_raw(2, 1, vec![-0.5, 0.0, 0.25, 0.5, 1.0, 1.5, 256.5, 1.0]).unwrap(),
        ),
    ];
    for source in sources {
        let decoded = DecodedImage::from_dynamic(source.clone());
        let options = ImageOptions::default().with_lossless(true);
        for format in [EncodeFormat::Png, EncodeFormat::Bmp, EncodeFormat::Webp] {
            let mut writer = Cursor::new(b"sentinel".to_vec());
            let result = encode(format, &decoded, options, &mut writer);
            assert!(
                matches!(result, Err(ImageError::LosslessColorUnsupported { color, .. }) if color == source.color())
            );
            assert_eq!(writer.into_inner(), b"sentinel");
        }
        let bytes = encode_to_memory(EncodeFormat::Tiff, &decoded, options).unwrap();
        let actual = image::load_from_memory(&bytes).unwrap();
        assert_eq!(actual.color(), source.color());
        assert_eq!(actual.as_bytes(), source.as_bytes());
    }
}

#[test]
fn dimension_refusal_preserves_existing_and_absent_paths() {
    let dir = tempfile::tempdir().unwrap();
    for (width, height) in [(16384, 1), (1, 16384)] {
        let source =
            DecodedImage::from_dynamic(DynamicImage::ImageRgba8(ImageBuffer::new(width, height)));
        for lossless in [false, true] {
            for existing in [false, true] {
                let path = dir.path().join("out.webp");
                if existing {
                    std::fs::write(&path, b"sentinel").unwrap();
                }
                let error = encode_to_path(
                    &path,
                    &source,
                    ImageOptions::default().with_lossless(lossless),
                )
                .unwrap_err();
                assert!(matches!(error, ImageError::TargetDimensionsExceeded { .. }));
                if existing {
                    assert_eq!(std::fs::read(&path).unwrap(), b"sentinel");
                    std::fs::remove_file(path).unwrap();
                } else {
                    assert!(!path.exists());
                }
            }
        }
    }
}

#[test]
fn in_range_webp_path_encode_succeeds() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("out.webp");
    let source = DecodedImage::from_dynamic(DynamicImage::ImageRgba8(ImageBuffer::new(16383, 1)));
    encode_to_path(&path, &source, ImageOptions::default().with_lossless(true)).unwrap();
    assert!(std::fs::metadata(&path).unwrap().len() > 0);
}
