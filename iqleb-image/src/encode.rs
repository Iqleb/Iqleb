use std::borrow::Cow;
use std::io::{BufWriter, Cursor, Seek, Write};
use std::path::Path;

use image::ColorType;

use crate::{
    extension_sentence, DecodedImage, EncodeFormat, ImageError, ImageOptions, ENCODE_EXTENSIONS,
};

mod bmp_encoder;
mod capability;
mod gif_encoder;
mod icon_encoder;
mod jpeg_encoder;
mod png_encoder;
mod pnm_encoder;
mod qoi_encoder;
mod tga_encoder;
mod tiff_encoder;
mod webp_encoder;

use bmp_encoder::encode_bmp;
pub use capability::profile_dropped;
use capability::validate_lossless;
pub(crate) use capability::{kept_profile, preserves};
use gif_encoder::{blend_partial_alpha, encode_gif};
pub use icon_encoder::encode_icon_set;
use jpeg_encoder::{encode_jpeg, encode_jpeg_within, validate_max_bytes};
use png_encoder::encode_png;
use pnm_encoder::encode_pnm;
use qoi_encoder::encode_qoi;
use tga_encoder::encode_tga;
use tiff_encoder::encode_tiff;
use webp_encoder::encode_webp_lossless;

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JpegFit {
    pub quality: u8,
    pub bytes: u64,
}

pub fn encode<W: Write + Seek>(
    format: EncodeFormat,
    image: &DecodedImage,
    options: ImageOptions,
    w: &mut W,
) -> Result<(), ImageError> {
    encode_reporting(format, image, options, w, || false).map(|_| ())
}

pub fn encode_reporting<W: Write + Seek>(
    format: EncodeFormat,
    image: &DecodedImage,
    options: ImageOptions,
    w: &mut W,
    cancelled: impl Fn() -> bool,
) -> Result<Option<JpegFit>, ImageError> {
    validate_lossless(format, image, options)?;
    validate_max_bytes(format, options)?;
    crate::check_target_dimensions(format, image.width(), image.height())?;
    let zeroed = (format != EncodeFormat::Tiff)
        .then(|| image.without_nan())
        .flatten();
    crate::guard::check_encode_memory(
        format,
        image.inner().color(),
        image.width(),
        image.height(),
        1 + u64::from(zeroed.is_some()),
    )?;
    if let Some(limit) = options.max_bytes() {
        crate::guard::check_capped_jpeg_encode_memory(
            image.inner().color(),
            image.width(),
            image.height(),
            1 + u64::from(zeroed.is_some()),
            limit,
        )?;
    }
    let image = zeroed.as_ref().unwrap_or(image);
    if let Some(limit) = options.max_bytes() {
        return encode_jpeg_within(image, limit, w, cancelled).map(Some);
    }
    match format {
        EncodeFormat::Png => encode_png(image, options.png_preset(), w),
        EncodeFormat::Jpeg => encode_jpeg(image, options.quality(), w),
        EncodeFormat::Bmp => encode_bmp(image, w),
        EncodeFormat::Tiff => encode_tiff(image, w),
        EncodeFormat::Webp => encode_webp_lossless(image, w),
        EncodeFormat::Gif => encode_gif(image, w),
        EncodeFormat::Tga => encode_tga(image, w),
        EncodeFormat::Pnm => encode_pnm(image, w),
        EncodeFormat::Qoi => encode_qoi(image, w),
        EncodeFormat::Ico | EncodeFormat::Icns => encode_icon_set(format, &[image], w),
    }
    .map(|()| None)
}

pub fn encode_to_memory(
    format: EncodeFormat,
    image: &DecodedImage,
    options: ImageOptions,
) -> Result<Vec<u8>, ImageError> {
    let mut buffer = Cursor::new(Vec::new());
    encode(format, image, options, &mut buffer)?;
    Ok(buffer.into_inner())
}

pub fn encode_to_path(
    path: &Path,
    image: &DecodedImage,
    options: ImageOptions,
) -> Result<(), ImageError> {
    let format = path
        .extension()
        .and_then(|e| e.to_str())
        .and_then(EncodeFormat::from_extension)
        .ok_or_else(|| ImageError::UnsupportedInput {
            path: path.display().to_string(),
            supported: extension_sentence(ENCODE_EXTENSIONS),
        })?;
    validate_lossless(format, image, options)?;
    crate::check_target_dimensions(format, image.width(), image.height())?;
    let file = std::fs::File::create(path).map_err(|source| ImageError::Write {
        path: path.display().to_string(),
        source,
    })?;
    let mut writer = BufWriter::new(file);
    encode(format, image, options, &mut writer)?;
    writer.flush().map_err(|source| ImageError::Write {
        path: path.display().to_string(),
        source,
    })?;
    Ok(())
}

fn encodable(format: EncodeFormat, image: &image::DynamicImage) -> Cow<'_, image::DynamicImage> {
    Cow::Owned(match (format, image.color()) {
        (EncodeFormat::Gif, ColorType::Rgb8) => return Cow::Borrowed(image),
        (EncodeFormat::Gif, _) => blend_partial_alpha(image.to_rgba8()).into(),
        (EncodeFormat::Bmp, ColorType::La8 | ColorType::La16) => image.to_rgba8().into(),
        (EncodeFormat::Tiff, ColorType::La8) => image.to_rgba8().into(),
        (EncodeFormat::Tiff, ColorType::La16) => image.to_rgba16().into(),
        (EncodeFormat::Tga, ColorType::L8 | ColorType::Rgb8 | ColorType::Rgba8) => {
            return Cow::Borrowed(image)
        }
        (EncodeFormat::Tga, ColorType::L16) => image.to_luma8().into(),
        (EncodeFormat::Tga, ColorType::Rgb16 | ColorType::Rgb32F) => image.to_rgb8().into(),
        (EncodeFormat::Tga, _) => image.to_rgba8().into(),
        (EncodeFormat::Qoi, ColorType::Rgb8 | ColorType::Rgba8) => return Cow::Borrowed(image),
        (EncodeFormat::Qoi, color) if color.has_alpha() => image.to_rgba8().into(),
        (EncodeFormat::Qoi, _) => image.to_rgb8().into(),
        (
            EncodeFormat::Pnm,
            ColorType::L8
            | ColorType::La8
            | ColorType::Rgb8
            | ColorType::Rgba8
            | ColorType::L16
            | ColorType::La16
            | ColorType::Rgb16
            | ColorType::Rgba16,
        ) => return Cow::Borrowed(image),
        (EncodeFormat::Pnm, ColorType::Rgb32F) => image.to_rgb16().into(),
        (EncodeFormat::Pnm, _) => image.to_rgba16().into(),
        (EncodeFormat::Png, ColorType::Rgb32F) => image.to_rgb16().into(),
        (EncodeFormat::Png, ColorType::Rgba32F) => image.to_rgba16().into(),
        _ => return Cow::Borrowed(image),
    })
}
