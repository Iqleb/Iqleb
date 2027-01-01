use std::io::{self, BufReader, Read, Seek};
use std::path::Path;

use image::{DynamicImage, ImageBuffer};
use tiff::decoder::{Decoder, DecodingResult};

use super::errors::{invalid_header, page_error, tiff_error};
use super::page_orientation;
use super::page_reader::TiffPageReader;
use crate::guard;
use crate::{DecodedImage, ImageError};

pub(super) use layout::{direct_layout, working_bytes, Direct};
#[cfg(test)]
pub(super) use layout::{working_bits_per_pixel, working_bytes_of};
pub(super) use pixels::{cmyk_to_rgb16, cmyk_to_rgb8, ycbcr_image};
use pixels::{
    float_image, integer_grey, interleaved, palette_image, straighten_rgba16, straighten_rgba8,
    trimmed, unpacked, unpremultiplied,
};

mod layout;
mod pixels;

pub(super) fn decode_direct<S: Read + Seek>(
    path: &Path,
    open: impl FnOnce() -> io::Result<S>,
    ifd_offset: u64,
    page: usize,
    layout: Direct,
    reversed: Vec<(u64, u64)>,
) -> Result<DecodedImage, ImageError> {
    let refuse = page_error(path, page, None);
    let file = open().map_err(|source| ImageError::Read {
        path: path.display().to_string(),
        source,
    })?;
    let reader = TiffPageReader::new(
        file,
        ifd_offset,
        matches!(
            layout,
            Direct::Palette { .. } | Direct::Interleaved { .. } | Direct::SpareFloat { .. }
        ),
    )
    .map_err(&refuse)?
    .with_reversed(reversed)
    .with_lossless()
    .map_err(&refuse)?
    .with_lzw_tail();
    let mut decoder = Decoder::new(BufReader::new(reader)).map_err(tiff_error(path, page))?;
    decoder = decoder.with_limits(decode_allocation_limits());
    let (width, height) = decoder.dimensions().map_err(tiff_error(path, page))?;
    let needed = working_bytes(&mut decoder, &layout).map_err(tiff_error(path, page))?;
    guard::decode_limits_for(guard::Decoding::Still(Some(image::ImageFormat::Tiff)))
        .reserve(needed)
        .map_err(&refuse)?;

    let orientation = page_orientation(&mut decoder, path, page)?;
    let planar = matches!(layout, Direct::AssociatedRgba { planar: true });
    let decoded = if planar {
        let mut planes = DecodingResult::U8(Vec::new());
        decoder
            .read_image_to_buffer(&mut planes)
            .map_err(tiff_error(path, page))?;
        match planes {
            DecodingResult::U8(planes) => DecodingResult::U8(interleaved(&planes)),
            DecodingResult::U16(planes) => DecodingResult::U16(interleaved(&planes)),
            other => other,
        }
    } else {
        decoder.read_image().map_err(tiff_error(path, page))?
    };
    let image = match (layout, decoded) {
        (Direct::Palette { bits, map }, DecodingResult::U8(indices)) => {
            palette_image(width, height, &map, unpacked(width, height, bits, &indices))
        }
        (Direct::Palette { map, .. }, DecodingResult::U16(indices)) => {
            palette_image(width, height, &map, indices.into_iter().map(usize::from))
        }
        (
            Direct::Float {
                samples,
                associated,
            },
            result,
        ) => float_image(width, height, samples, associated, result),
        (
            Direct::SpareFloat {
                samples,
                keep,
                associated,
            },
            decoded,
        ) => {
            let samples = usize::from(samples);
            let kept = match decoded {
                DecodingResult::F16(all) => DecodingResult::F16(trimmed(&all, samples, keep)),
                DecodingResult::F32(all) => DecodingResult::F32(trimmed(&all, samples, keep)),
                DecodingResult::F64(all) => DecodingResult::F64(trimmed(&all, samples, keep)),
                other => other,
            };
            float_image(width, height, keep as u16, associated, kept)
        }
        (Direct::AssociatedRgba { .. }, DecodingResult::U8(mut samples)) => {
            straighten_rgba8(&mut samples);
            ImageBuffer::from_raw(width, height, samples).map(DynamicImage::ImageRgba8)
        }
        (Direct::AssociatedRgba { .. }, DecodingResult::U16(mut samples)) => {
            straighten_rgba16(&mut samples);
            ImageBuffer::from_raw(width, height, samples).map(DynamicImage::ImageRgba16)
        }
        (
            Direct::Interleaved {
                samples,
                cmyk: true,
                ..
            },
            DecodingResult::U8(all),
        ) => {
            let rgb = all
                .chunks_exact(samples.into())
                .flat_map(|pixel| cmyk_to_rgb8([pixel[0], pixel[1], pixel[2], pixel[3]]))
                .collect();
            ImageBuffer::from_raw(width, height, rgb).map(DynamicImage::ImageRgb8)
        }
        (
            Direct::Interleaved {
                samples,
                cmyk: true,
                ..
            },
            DecodingResult::U16(all),
        ) => {
            let rgb = all
                .chunks_exact(samples.into())
                .flat_map(|pixel| cmyk_to_rgb16([pixel[0], pixel[1], pixel[2], pixel[3]]))
                .collect();
            ImageBuffer::from_raw(width, height, rgb).map(DynamicImage::ImageRgb16)
        }
        (
            Direct::Interleaved {
                samples,
                keep,
                associated,
                ..
            },
            DecodingResult::U8(all),
        ) => {
            let mut kept = trimmed(&all, samples.into(), keep);
            if associated {
                straighten_rgba8(&mut kept);
            }
            match keep {
                3 => ImageBuffer::from_raw(width, height, kept).map(DynamicImage::ImageRgb8),
                _ => ImageBuffer::from_raw(width, height, kept).map(DynamicImage::ImageRgba8),
            }
        }
        (
            Direct::Interleaved {
                samples,
                keep,
                associated,
                ..
            },
            DecodingResult::U16(all),
        ) => {
            let mut kept = trimmed(&all, samples.into(), keep);
            if associated {
                straighten_rgba16(&mut kept);
            }
            match keep {
                3 => ImageBuffer::from_raw(width, height, kept).map(DynamicImage::ImageRgb16),
                _ => ImageBuffer::from_raw(width, height, kept).map(DynamicImage::ImageRgba16),
            }
        }
        (Direct::PackedGrey { bits }, DecodingResult::U8(packed)) => ImageBuffer::from_raw(
            width,
            height,
            unpacked(width, height, bits, &packed)
                .map(|level| (level * 255 / ((1 << bits) - 1)) as u8)
                .collect(),
        )
        .map(DynamicImage::ImageLuma8),
        (Direct::IntegerGrey, result) => integer_grey(width, height, result),
        (Direct::GreyAlpha { associated, .. }, DecodingResult::U8(mut samples)) => {
            if associated {
                for pixel in samples.as_chunks_mut::<2>().0 {
                    pixel[0] = unpremultiplied(u32::from(pixel[0]), u32::from(pixel[1]), 255) as u8;
                }
            }
            ImageBuffer::from_raw(width, height, samples).map(DynamicImage::ImageLumaA8)
        }
        (Direct::GreyAlpha { associated, .. }, DecodingResult::U16(mut samples)) => {
            if associated {
                for pixel in samples.as_chunks_mut::<2>().0 {
                    pixel[0] =
                        unpremultiplied(u32::from(pixel[0]), u32::from(pixel[1]), 65535) as u16;
                }
            }
            ImageBuffer::from_raw(width, height, samples).map(DynamicImage::ImageLumaA16)
        }
        (
            Direct::YCbCr {
                coefficients,
                reference,
            },
            DecodingResult::U8(samples),
        ) => ycbcr_image(width, height, coefficients, reference, &samples),
        _ => None,
    };
    let mut image =
        image.ok_or_else(|| refuse(invalid_header("decoded samples don't fill the TIFF page")))?;
    image.apply_orientation(orientation);
    Ok(DecodedImage::from_dynamic(image))
}

fn decode_allocation_limits() -> tiff::decoder::Limits {
    let bytes = usize::try_from(guard::decode_alloc_bytes(guard::Decoding::Still(Some(
        image::ImageFormat::Tiff,
    ))))
    .unwrap_or(usize::MAX);
    let mut limits = tiff::decoder::Limits::default();
    limits.decoding_buffer_size = bytes;
    limits.intermediate_buffer_size = bytes;
    limits.ifd_value_size = bytes;
    limits
}
