use std::borrow::Cow;
use std::io::Write;

use image::codecs::webp::WebPEncoder;
use image::{ExtendedColorType, ImageEncoder};

use super::kept_profile;
use crate::{DecodedImage, EncodeFormat, ImageError};
pub(super) fn encode_webp_lossless<W: Write>(
    image: &DecodedImage,
    w: &mut W,
) -> Result<(), ImageError> {
    let pixels = match image.inner() {
        image::DynamicImage::ImageRgba8(rgba) => Cow::Borrowed(rgba.as_raw()),
        other => Cow::Owned(other.to_rgba8().into_raw()),
    };
    let mut encoder = WebPEncoder::new_lossless(&mut *w);
    if let Some(profile) = kept_profile(EncodeFormat::Webp, image) {
        let _ = encoder.set_icc_profile(profile.to_vec());
    }
    encoder
        .encode(
            &pixels,
            image.width(),
            image.height(),
            ExtendedColorType::Rgba8,
        )
        .map_err(|source| ImageError::EncodeFailed {
            format: "WebP",
            source,
        })
}
