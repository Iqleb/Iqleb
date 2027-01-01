use image::ColorType;

use crate::{DecodedImage, EncodeFormat, ImageError, ImageOptions};
pub(super) fn validate_lossless(
    format: EncodeFormat,
    image: &DecodedImage,
    options: ImageOptions,
) -> Result<(), ImageError> {
    if !options.lossless() {
        return Ok(());
    }
    if !format.supports_lossless() {
        return Err(ImageError::NoLosslessMode {
            format: format.label(),
            reason: no_lossless_reason(format),
        });
    }
    if let Some(color) = image.reduced_from() {
        return Err(ImageError::LosslessReducedOnRead {
            format: format.label(),
            color,
        });
    }
    if !preserves(format, image) {
        return Err(ImageError::LosslessColorUnsupported {
            format: format.label(),
            color: image.inner().color(),
        });
    }
    Ok(())
}

pub(crate) fn preserves(format: EncodeFormat, image: &DecodedImage) -> bool {
    image.reduced_from().is_none() && preserves_samples(format, image.inner().color())
}

fn preserves_samples(format: EncodeFormat, color: ColorType) -> bool {
    match format {
        EncodeFormat::Png | EncodeFormat::Ico | EncodeFormat::Icns | EncodeFormat::Pnm => matches!(
            color,
            ColorType::L8
                | ColorType::La8
                | ColorType::Rgb8
                | ColorType::Rgba8
                | ColorType::L16
                | ColorType::La16
                | ColorType::Rgb16
                | ColorType::Rgba16
        ),
        EncodeFormat::Tiff => matches!(
            color,
            ColorType::L8
                | ColorType::Rgb8
                | ColorType::Rgba8
                | ColorType::L16
                | ColorType::Rgb16
                | ColorType::Rgba16
                | ColorType::Rgb32F
                | ColorType::Rgba32F
        ),
        EncodeFormat::Bmp | EncodeFormat::Tga => {
            matches!(color, ColorType::L8 | ColorType::Rgb8 | ColorType::Rgba8)
        }
        EncodeFormat::Webp => matches!(
            color,
            ColorType::L8 | ColorType::La8 | ColorType::Rgb8 | ColorType::Rgba8
        ),
        EncodeFormat::Qoi => matches!(color, ColorType::Rgb8 | ColorType::Rgba8),
        EncodeFormat::Jpeg | EncodeFormat::Gif => false,
    }
}

fn no_lossless_reason(format: EncodeFormat) -> &'static str {
    match format {
        EncodeFormat::Jpeg => {
            "its compression is lossy by design — choose PNG, BMP, TIFF or WebP for lossless output."
        }
        EncodeFormat::Gif => {
            "it is palette-quantized by design — choose PNG, BMP, TIFF or WebP for lossless output."
        }
        _ => unreachable!("only JPEG and GIF fail supports_lossless"),
    }
}

pub fn profile_dropped(format: EncodeFormat, image: &DecodedImage) -> bool {
    image.icc_profile().is_some() && kept_profile(format, image).is_none()
}

pub(crate) fn kept_profile(format: EncodeFormat, image: &DecodedImage) -> Option<&[u8]> {
    let profile = image.icc_profile()?;
    let space = profile.get(16..20)?;
    let color = image.inner().color();
    let keeps = if color.has_color() {
        space == b"RGB "
            && matches!(
                format,
                EncodeFormat::Png | EncodeFormat::Jpeg | EncodeFormat::Webp | EncodeFormat::Tiff
            )
    } else {
        space == b"GRAY"
            && (format == EncodeFormat::Png || (format == EncodeFormat::Tiff && !color.has_alpha()))
    };
    keeps.then_some(profile)
}
