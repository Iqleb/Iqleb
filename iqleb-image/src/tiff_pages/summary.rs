use std::io::{BufReader, Read, Seek};
use std::path::Path;

use image::codecs::tiff::TiffDecoder;
use image::ImageDecoder;
use tiff::decoder::Decoder;
use tiff::tags::Tag;

use super::errors::{map_image_error, tiff_error};
use super::{direct_layout, open_file, page_reader, unsupported_jpeg_frame, walk, Direct};
use crate::decode::color_type_from;
use crate::{ColorType, HeaderSummary, ImageError};

pub(crate) fn summary(path: &Path, index: usize) -> Result<HeaderSummary, ImageError> {
    let found = walk(path, |seen, page| {
        (seen == index).then(|| {
            page.and_then(|(locator, offset)| page_summary(path, locator, offset, index + 1))
        })
    })?;
    found.unwrap_or_else(|count| {
        Err(ImageError::FrameOutOfRange {
            path: path.display().to_string(),
            index,
            count,
        })
    })
}

fn page_summary<R: Read + Seek>(
    path: &Path,
    locator: &mut Decoder<R>,
    offset: u64,
    page: usize,
) -> Result<HeaderSummary, ImageError> {
    let (width, height) = locator.dimensions().map_err(tiff_error(path, page))?;
    if let Some(variant) =
        unsupported_jpeg_frame(locator, || open_file(path)).map_err(tiff_error(path, page))?
    {
        return Err(ImageError::UnsupportedTiffPage {
            path: path.display().to_string(),
            page,
            variant,
        });
    }
    let wide = locator
        .colortype()
        .is_ok_and(|colour| colour.bit_depth() > 8);
    let color_type = match direct_layout(locator).map_err(tiff_error(path, page))? {
        Some(Direct::Refused(variant)) => {
            return Err(ImageError::UnsupportedTiffPage {
                path: path.display().to_string(),
                page,
                variant,
            })
        }
        Some(layout) => direct_color(&layout, wide, integer_grey_is_signed_byte(locator)),
        None => {
            let reader = page_reader(path, offset)?;
            let decoder = TiffDecoder::new(BufReader::new(reader))
                .map_err(|source| map_image_error(&path.display().to_string(), source))?;
            color_type_from(decoder.color_type())
        }
    };
    Ok(HeaderSummary {
        width,
        height,
        color_type,
    })
}

fn integer_grey_is_signed_byte<R: Read + Seek>(locator: &mut Decoder<R>) -> bool {
    let mut first = |tag| {
        locator
            .find_tag_unsigned_vec::<u16>(tag)
            .ok()
            .flatten()
            .and_then(|values| values.first().copied())
    };
    first(Tag::SampleFormat) == Some(2) && first(Tag::BitsPerSample) == Some(8)
}

fn direct_color(layout: &Direct, wide: bool, signed_byte: bool) -> ColorType {
    match layout {
        Direct::Palette { .. } | Direct::YCbCr { .. } => ColorType::Rgb8,
        Direct::Float { samples: 1 | 3, .. } => ColorType::Rgb32F,
        Direct::Float { .. } => ColorType::Rgba32F,
        Direct::SpareFloat { keep: 3, .. } => ColorType::Rgb32F,
        Direct::SpareFloat { .. } => ColorType::Rgba32F,
        Direct::AssociatedRgba { .. } if wide => ColorType::Rgba16,
        Direct::AssociatedRgba { .. } => ColorType::Rgba8,
        Direct::GreyAlpha { bits: 16, .. } => ColorType::La16,
        Direct::GreyAlpha { .. } => ColorType::La8,
        Direct::PackedGrey { .. } => ColorType::L8,
        Direct::IntegerGrey if signed_byte => ColorType::L8,
        Direct::IntegerGrey => ColorType::L16,
        Direct::Interleaved { cmyk: true, .. } | Direct::Interleaved { keep: 3, .. } if wide => {
            ColorType::Rgb16
        }
        Direct::Interleaved { cmyk: true, .. } | Direct::Interleaved { keep: 3, .. } => {
            ColorType::Rgb8
        }
        Direct::Interleaved { .. } if wide => ColorType::Rgba16,
        Direct::Interleaved { .. } => ColorType::Rgba8,
        Direct::Refused(_) => ColorType::Other,
    }
}
