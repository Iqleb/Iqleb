use super::*;

#[test]
fn png_presets_round_trip_rgba8_exactly() {
    let photo = (0..256u32)
        .flat_map(|y| (0..256u32).map(move |x| (x, y)))
        .flat_map(|(x, y)| {
            let wave = ((x as f32 * 0.1).sin() * 127.0 + 128.0) as u8;
            [
                (x * 3 + y * 5) as u8,
                wave.wrapping_add((y % 64) as u8),
                (x ^ y) as u8,
                255,
            ]
        })
        .collect();
    let photo = DecodedImage::from_rgba8(256, 256, photo).unwrap();
    for source in [test_image(), photo] {
        for preset in [
            None,
            Some(PngPreset::Default),
            Some(PngPreset::Fast),
            Some(PngPreset::Best),
        ] {
            let options = ImageOptions::default().with_png_preset(preset);
            let decoded = encode_decode(EncodeFormat::Png, &source, options);
            assert_eq!(rgba(&decoded), rgba(&source), "preset: {preset:?}");
        }
    }
}

#[test]
fn png_presets_preserve_native_16bit_depth_and_alpha() {
    use image::{ImageBuffer, Luma, LumaA, Rgb, Rgba};

    let luma16: ImageBuffer<Luma<u16>, Vec<u16>> =
        ImageBuffer::from_raw(4, 4, (0..16u16).map(|v| v * 4000).collect()).unwrap();
    let img_luma16 = DecodedImage::from_dynamic(image::DynamicImage::ImageLuma16(luma16));

    let luma_a16: ImageBuffer<LumaA<u16>, Vec<u16>> = ImageBuffer::from_raw(
        4,
        4,
        (0..16u16)
            .flat_map(|v| [v * 4000, 65535 - v * 2000])
            .collect(),
    )
    .unwrap();
    let img_luma_a16 = DecodedImage::from_dynamic(image::DynamicImage::ImageLumaA16(luma_a16));

    let rgb16: ImageBuffer<Rgb<u16>, Vec<u16>> = ImageBuffer::from_raw(
        4,
        4,
        (0..16u16)
            .flat_map(|v| [v * 4000, v * 3000, v * 2000])
            .collect(),
    )
    .unwrap();
    let img_rgb16 = DecodedImage::from_dynamic(image::DynamicImage::ImageRgb16(rgb16));

    let rgba16: ImageBuffer<Rgba<u16>, Vec<u16>> = ImageBuffer::from_raw(
        4,
        4,
        (0..16u16)
            .flat_map(|v| [v * 4000, v * 3000, v * 2000, 65535 - v * 1000])
            .collect(),
    )
    .unwrap();
    let img_rgba16 = DecodedImage::from_dynamic(image::DynamicImage::ImageRgba16(rgba16));

    for (label, fixture) in [
        ("Luma16", img_luma16),
        ("LumaA16", img_luma_a16),
        ("Rgb16", img_rgb16),
        ("Rgba16", img_rgba16),
    ] {
        for preset in [
            None,
            Some(PngPreset::Default),
            Some(PngPreset::Fast),
            Some(PngPreset::Best),
        ] {
            let options = ImageOptions::default().with_png_preset(preset);
            let decoded = encode_decode(EncodeFormat::Png, &fixture, options);
            assert_eq!(
                decoded.inner().color(),
                fixture.inner().color(),
                "{label} color mismatch with {preset:?}"
            );
            assert_eq!(
                decoded.inner().as_bytes(),
                fixture.inner().as_bytes(),
                "{label} sample bytes mismatch with {preset:?}"
            );
        }
    }
}

#[test]
fn png_preset_is_ignored_for_non_png_formats() {
    let source = test_image();
    for format in [
        EncodeFormat::Jpeg,
        EncodeFormat::Bmp,
        EncodeFormat::Tiff,
        EncodeFormat::Webp,
        EncodeFormat::Gif,
    ] {
        let default_bytes = encode_to_memory(format, &source, ImageOptions::default()).unwrap();
        let preset_bytes = encode_to_memory(
            format,
            &source,
            ImageOptions::default().with_png_preset(Some(PngPreset::Fast)),
        )
        .unwrap();
        assert_eq!(
            default_bytes, preset_bytes,
            "{format:?} output differed when png_preset was provided"
        );
    }
}

#[test]
fn an_omitted_png_preset_writes_the_bytes_of_fast_not_default() {
    let mut pixels = Vec::with_capacity(256 * 256 * 4);
    for y in 0..256u32 {
        for x in 0..256u32 {
            pixels.extend_from_slice(&[x as u8, y as u8, ((x + y) / 2) as u8, 255]);
        }
    }
    let image = DecodedImage::from_rgba8(256, 256, pixels).unwrap();
    let encode = |preset| {
        encode_to_memory(
            EncodeFormat::Png,
            &image,
            ImageOptions::default().with_png_preset(preset),
        )
        .unwrap()
    };
    let omitted = encode(None);
    assert_eq!(omitted, encode(Some(PngPreset::Fast)));
    assert_ne!(omitted, encode(Some(PngPreset::Default)));
}
