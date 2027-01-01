#[path = "support/sample_depth.rs"]
mod sample_depth;

use image::{ColorType, DynamicImage, ImageBuffer, Rgba, RgbaImage};
use iqleb_image::{
    decode_from_memory, encode_to_memory, DecodedImage, EncodeFormat, ImageOptions, PngPreset,
};
use sample_depth::patterns16;

fn tile(alpha: [u8; 3]) -> DynamicImage {
    RgbaImage::from_fn(4, 3, |x, y| {
        Rgba([
            x as u8 * 60,
            y as u8 * 90,
            255 - x as u8 * 40,
            alpha[y as usize],
        ])
    })
    .into()
}

fn every_color_type(base: &DynamicImage) -> [DynamicImage; 10] {
    [
        base.to_luma8().into(),
        base.to_luma_alpha8().into(),
        base.to_luma16().into(),
        base.to_luma_alpha16().into(),
        base.to_rgb8().into(),
        base.to_rgba8().into(),
        base.to_rgb16().into(),
        base.to_rgba16().into(),
        base.to_rgb32f().into(),
        base.to_rgba32f().into(),
    ]
}

fn converted(format: EncodeFormat, source: &DynamicImage, options: ImageOptions) -> Vec<u8> {
    encode_to_memory(format, &DecodedImage::from_dynamic(source.clone()), options)
        .unwrap_or_else(|e| panic!("{format:?} refused {:?}: {e}", source.color()))
}

fn rgba8(bytes: &[u8]) -> (u32, u32, Vec<u8>) {
    decode_from_memory(bytes).unwrap().to_rgba8()
}

#[test]
fn every_decoded_color_type_converts_to_every_target_without_lossless() {
    for source in every_color_type(&tile([255; 3])) {
        for format in EncodeFormat::ALL
            .into_iter()
            .filter(|format| *format != EncodeFormat::Icns)
        {
            for preset in [None, Some(PngPreset::Best)] {
                let options = ImageOptions::default().with_png_preset(preset);
                let (width, height, pixels) = rgba8(&converted(format, &source, options));
                assert_eq!((width, height), (4, 3), "{format:?} {:?}", source.color());
                if format != EncodeFormat::Jpeg {
                    assert_eq!(
                        pixels,
                        source.to_rgba8().into_raw(),
                        "{format:?} {:?} {preset:?}",
                        source.color()
                    );
                }
            }
        }
    }
}

#[test]
fn alpha_survives_png_tiff_and_webp_and_is_blended_or_binary_in_gif() {
    for source in every_color_type(&tile([0, 128, 255])) {
        if !source.color().has_alpha() {
            continue;
        }
        let expected = source.to_rgba8().into_raw();
        for format in [
            EncodeFormat::Png,
            EncodeFormat::Tiff,
            EncodeFormat::Webp,
            EncodeFormat::Gif,
        ] {
            let (_, _, pixels) = rgba8(&converted(format, &source, ImageOptions::default()));
            for (got, want) in pixels.chunks(4).zip(expected.chunks(4)) {
                if format != EncodeFormat::Gif {
                    assert_eq!(got, want, "{format:?} {:?}", source.color());
                } else if want[3] == 0 {
                    assert_eq!(got[3], 0, "{:?}", source.color());
                } else {
                    let alpha = u16::from(want[3]);
                    let blended = [want[0], want[1], want[2]]
                        .map(|c| ((u16::from(c) * alpha + 255 * (255 - alpha) + 127) / 255) as u8);
                    assert_eq!(
                        got,
                        [blended[0], blended[1], blended[2], 255],
                        "{:?}",
                        source.color()
                    );
                }
            }
        }
    }
}

#[test]
fn tiff_and_png_keep_the_sample_depth_they_can_store() {
    let grey_alpha = patterns16()[1].clone();
    let float = DynamicImage::ImageRgba32F(
        ImageBuffer::from_raw(2, 1, vec![0.3, -0.5, 1.5, 0.6, 0.1, 0.2, 0.9, 0.0]).unwrap(),
    );
    for (format, source, stored) in [
        (
            EncodeFormat::Tiff,
            grey_alpha.to_luma_alpha8().into(),
            ColorType::Rgba8,
        ),
        (EncodeFormat::Tiff, grey_alpha, ColorType::Rgba16),
        (
            EncodeFormat::Png,
            float.to_rgb32f().into(),
            ColorType::Rgb16,
        ),
        (EncodeFormat::Png, float, ColorType::Rgba16),
    ] {
        for preset in [None, Some(PngPreset::Best)] {
            let options = ImageOptions::default().with_png_preset(preset);
            let decoded = image::load_from_memory(&converted(format, &source, options)).unwrap();
            let label = format!("{format:?} {:?} {preset:?}", source.color());
            assert_eq!(decoded.color(), stored, "{label}");
            assert_eq!(decoded.to_rgba16(), source.to_rgba16(), "{label}");
        }
    }
}
