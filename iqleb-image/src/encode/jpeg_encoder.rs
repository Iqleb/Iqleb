use std::io::Write;

use image::codecs::jpeg::{JpegEncoder, PixelDensity, PixelDensityUnit};
use image::ImageEncoder;
use image::{GenericImageView, Rgb, Rgba};

use super::{kept_profile, JpegFit};
use crate::{DecodedImage, EncodeFormat, ImageError, ImageOptions, MAX_QUALITY, MIN_QUALITY};
pub(super) fn validate_max_bytes(
    format: EncodeFormat,
    options: ImageOptions,
) -> Result<(), ImageError> {
    if options.max_bytes().is_none() {
        return Ok(());
    }
    if format != EncodeFormat::Jpeg {
        return Err(ImageError::MaxBytesNotJpeg {
            format: format.label(),
        });
    }
    Ok(())
}

struct CappedWriter {
    limit: u64,
    bytes: Vec<u8>,
    overflowed: bool,
}

impl Write for CappedWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.bytes.len() as u64 + buf.len() as u64 > self.limit {
            self.overflowed = true;
            return Err(std::io::Error::new(
                std::io::ErrorKind::WriteZero,
                "over the maximum output size",
            ));
        }
        self.bytes.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

pub(super) fn encode_jpeg_within<W: Write>(
    image: &DecodedImage,
    limit: u64,
    w: &mut W,
    cancelled: impl Fn() -> bool,
) -> Result<JpegFit, ImageError> {
    let (mut low, mut high) = (MIN_QUALITY, MAX_QUALITY);
    let mut best: Option<(u8, Vec<u8>)> = None;
    while low <= high {
        if cancelled() {
            return Err(ImageError::EncodeCancelled);
        }
        let quality = low + (high - low) / 2;
        let mut capped = CappedWriter {
            limit,
            bytes: Vec::new(),
            overflowed: false,
        };
        match encode_jpeg(image, quality, &mut capped) {
            Ok(()) => {
                best = Some((quality, capped.bytes));
                low = quality + 1;
            }
            Err(_) if capped.overflowed => high = quality - 1,
            Err(error) => return Err(error),
        }
    }
    let (quality, bytes) = best.ok_or(ImageError::MaxBytesUnattainable {
        limit,
        width: image.width(),
        height: image.height(),
    })?;
    w.write_all(&bytes)
        .map_err(|source| ImageError::EncodeFailed {
            format: "JPEG",
            source: image::ImageError::IoError(source),
        })?;
    Ok(JpegFit {
        quality,
        bytes: bytes.len() as u64,
    })
}

pub(super) fn encode_jpeg<W: Write>(
    image: &DecodedImage,
    quality: u8,
    w: &mut W,
) -> Result<(), ImageError> {
    let mut encoder = JpegEncoder::new_with_quality(&mut *w, quality);
    if let Some(resolution) = image.resolution() {
        encoder.set_pixel_density(PixelDensity {
            density: (resolution.x.round() as u16, resolution.y.round() as u16),
            unit: PixelDensityUnit::Inches,
        });
    }
    if let Some(profile) = kept_profile(EncodeFormat::Jpeg, image) {
        let _ = encoder.set_icc_profile(profile.to_vec());
    }
    encoder
        .encode_image(&OverWhite(image.inner()))
        .map_err(|source| ImageError::EncodeFailed {
            format: "JPEG",
            source,
        })
}

pub(super) fn over_white(channel: u8, alpha: u8) -> u8 {
    ((u16::from(channel) * u16::from(alpha) + 255 * u16::from(255 - alpha) + 127) / 255) as u8
}

struct OverWhite<'a>(&'a image::DynamicImage);

impl GenericImageView for OverWhite<'_> {
    type Pixel = Rgb<u8>;

    fn dimensions(&self) -> (u32, u32) {
        self.0.dimensions()
    }

    fn get_pixel(&self, x: u32, y: u32) -> Rgb<u8> {
        let Rgba([r, g, b, a]) = self.0.get_pixel(x, y);
        Rgb([r, g, b].map(|c| over_white(c, a)))
    }
}
