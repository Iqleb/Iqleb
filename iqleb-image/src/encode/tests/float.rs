use super::*;

fn float_rgb(samples: &[f32]) -> DecodedImage {
    let raw = samples.iter().flat_map(|&v| [v, v, v]).collect();
    DecodedImage::from_dynamic(image::DynamicImage::ImageRgb32F(
        image::ImageBuffer::from_raw(samples.len() as u32, 1, raw).unwrap(),
    ))
}

#[test]
fn float_reduction_maps_nan_to_black_and_keeps_clamping() {
    let source = float_rgb(&[
        0.0,
        1.0,
        0.5,
        2.0,
        -1.0,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
    ]);
    let png = encode_decode(EncodeFormat::Png, &source, ImageOptions::default());
    let DynamicImage::ImageRgb16(png) = png.inner() else {
        panic!("expected 16-bit PNG")
    };
    let reds: Vec<u16> = png.pixels().map(|p| p[0]).collect();
    assert_eq!(reds, [0, 65535, 32768, 65535, 0, 0, 65535, 0]);
    for format in [EncodeFormat::Bmp, EncodeFormat::Webp] {
        let decoded = encode_decode(format, &source, ImageOptions::default());
        let (_, _, rgba) = rgba(&decoded);
        let reds: Vec<u8> = rgba.chunks(4).map(|p| p[0]).collect();
        assert_eq!(reds, [0, 255, 128, 255, 0, 0, 255, 0], "{format:?}");
    }
}

#[test]
fn float_nan_is_black_in_every_integer_target() {
    let source = float_rgb(&[f32::NAN; 64]);
    for format in [
        EncodeFormat::Png,
        EncodeFormat::Bmp,
        EncodeFormat::Webp,
        EncodeFormat::Jpeg,
        EncodeFormat::Gif,
    ] {
        let decoded = encode_decode(format, &source, ImageOptions::default());
        let (_, _, rgba) = rgba(&decoded);
        assert!(
            rgba.chunks(4).all(|p| p[..3].iter().all(|&c| c <= 1)),
            "{format:?}"
        );
    }
}

#[test]
fn float_tiff_output_keeps_nan_as_stored() {
    let source = float_rgb(&[0.5, f32::NAN]);
    let decoded = encode_decode(EncodeFormat::Tiff, &source, ImageOptions::default());
    let DynamicImage::ImageRgb32F(decoded) = decoded.inner() else {
        panic!("expected float TIFF")
    };
    assert_eq!(decoded.get_pixel(0, 0).0, [0.5; 3]);
    assert!(decoded.get_pixel(1, 0).0.iter().all(|v| v.is_nan()));
}
