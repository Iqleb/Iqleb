use image::DynamicImage;
use iqleb_image::{encode_to_memory, DecodedImage, EncodeFormat, ImageError, ImageOptions};

const RGBA8_AT_THE_FIXED_LIMIT: u32 = 8192;

fn rgba(width: u32, height: u32) -> DecodedImage {
    DecodedImage::from_dynamic(DynamicImage::new_rgba8(width, height))
}

#[test]
fn without_a_budget_the_library_keeps_its_fixed_limit_inclusive() {
    let image = rgba(RGBA8_AT_THE_FIXED_LIMIT, RGBA8_AT_THE_FIXED_LIMIT);
    assert!(encode_to_memory(EncodeFormat::Webp, &image, ImageOptions::default()).is_ok());
}

#[test]
fn without_a_budget_one_row_past_the_fixed_limit_is_refused() {
    let image = rgba(RGBA8_AT_THE_FIXED_LIMIT, RGBA8_AT_THE_FIXED_LIMIT + 1);
    let error = encode_to_memory(EncodeFormat::Webp, &image, ImageOptions::default()).unwrap_err();
    assert!(
        matches!(error, ImageError::EncodeNeedsMemory { .. }),
        "{error:?}"
    );
}
