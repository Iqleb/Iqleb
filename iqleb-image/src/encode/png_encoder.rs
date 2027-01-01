use std::io::Write;

use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::ImageEncoder;

use super::{encodable, kept_profile};
use crate::png_phys::PhysWriter;
use crate::{DecodedImage, EncodeFormat, ImageError, PngPreset};
pub(super) fn encode_png<W: Write>(
    image: &DecodedImage,
    preset: Option<PngPreset>,
    w: &mut W,
) -> Result<(), ImageError> {
    let compression = match preset {
        None | Some(PngPreset::Fast) => CompressionType::Fast,
        Some(PngPreset::Default) => CompressionType::Default,
        Some(PngPreset::Best) => CompressionType::Best,
    };
    let mut encoder = PngEncoder::new_with_quality(
        PhysWriter::new(&mut *w, image.resolution()),
        compression,
        FilterType::Adaptive,
    );
    if let Some(profile) = kept_profile(EncodeFormat::Png, image) {
        let _ = encoder.set_icc_profile(profile.to_vec());
    }
    encodable(EncodeFormat::Png, image.inner())
        .write_with_encoder(encoder)
        .map_err(|source| ImageError::EncodeFailed {
            format: "PNG",
            source,
        })
}
