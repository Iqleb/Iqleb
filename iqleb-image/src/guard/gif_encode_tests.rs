use image::ColorType;

use super::*;

const PEAK_BYTES_PER_PIXEL: [(ColorType, u64); 10] = [
    (ColorType::L8, 6),
    (ColorType::La8, 7),
    (ColorType::Rgb8, 8),
    (ColorType::Rgba8, 9),
    (ColorType::L16, 7),
    (ColorType::La16, 9),
    (ColorType::Rgb16, 11),
    (ColorType::Rgba16, 13),
    (ColorType::Rgb32F, 17),
    (ColorType::Rgba32F, 21),
];

#[test]
fn each_colour_type_is_charged_its_measured_peak() {
    for (color, per_pixel) in PEAK_BYTES_PER_PIXEL {
        assert_eq!(
            gif_encode_bytes(color, 1000, 1000, 1),
            1_000_000 * per_pixel,
            "{color:?}"
        );
    }
}

#[test]
fn a_second_copy_of_the_source_adds_only_the_source_bytes() {
    assert_eq!(
        gif_encode_bytes(ColorType::Rgb32F, 1000, 1000, 2),
        29_000_000
    );
    assert_eq!(
        gif_encode_bytes(ColorType::Rgba32F, 1000, 1000, 2),
        37_000_000
    );
}

#[test]
fn the_ceiling_is_inclusive_for_every_colour_type() {
    for (color, per_pixel) in PEAK_BYTES_PER_PIXEL {
        let fits = (MAX_DECODE_ALLOC_BYTES / per_pixel) as u32;
        assert!(
            check_encode_memory(EncodeFormat::Gif, color, fits, 1, 1).is_ok(),
            "{color:?}"
        );
        let err = check_encode_memory(EncodeFormat::Gif, color, fits + 1, 1, 1).unwrap_err();
        assert!(
            matches!(err, ImageError::EncodeNeedsMemory { .. }),
            "{color:?}"
        );
    }
}

#[test]
fn the_refusal_names_the_canvas_and_the_charge() {
    let message = check_encode_memory(EncodeFormat::Gif, ColorType::L8, 32_768, 8_192, 1)
        .unwrap_err()
        .to_string();
    assert_eq!(
        message,
        "writing this image needs more memory than is safe to use — the decoder refused it \
         against Iqleb's limits (32768 per axis, 512.0 MiB of working memory): writing a \
         32768×8192 L8 image as GIF needs 1.5 GiB of working memory"
    );
}

#[test]
fn an_uncapped_jpeg_encode_is_not_charged() {
    for (color, _) in PEAK_BYTES_PER_PIXEL {
        assert!(
            check_encode_memory(EncodeFormat::Jpeg, color, u32::MAX, u32::MAX, 2).is_ok(),
            "{color:?}"
        );
    }
}
