use std::path::Path;

use super::open::{invalid_file, open_path_as};
use super::{color_type_from, decode_for_inspection};
use crate::guard;
use crate::{ColorType, DecodeFormat, ImageError, ImageMemoryDetail};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeaderSummary {
    pub width: u32,
    pub height: u32,
    pub color_type: ColorType,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InspectSummary {
    pub width: u32,
    pub height: u32,
    pub color_type: ColorType,
    pub frames: usize,
    pub transparent: Option<bool>,
}

pub fn inspect_summary(path: &Path, frame: Option<usize>) -> Result<InspectSummary, ImageError> {
    if crate::svg::is_svg(path) {
        let summary = crate::svg::summary_path(path, frame)?;
        return Ok(InspectSummary {
            width: summary.width,
            height: summary.height,
            color_type: summary.color_type,
            frames: 1,
            transparent: None,
        });
    }
    let mut transparent = None;
    let HeaderSummary {
        width,
        height,
        color_type,
    } = match decode_for_inspection(path, frame) {
        Ok(image) => {
            transparent = Some(image.has_transparency());
            HeaderSummary {
                width: image.width(),
                height: image.height(),
                color_type: image.color_type(),
            }
        }
        Err(
            refusal @ ImageError::NeedsMemory {
                detail: ImageMemoryDetail::DecoderLimits { .. },
                ..
            },
        ) => read_summary_from_path(path, frame).map_err(|_| refusal)?,
        Err(error) => return Err(error),
    };
    let frames = crate::frame_count_for_inspection(path)?;
    Ok(InspectSummary {
        width,
        height,
        color_type,
        frames,
        transparent: transparent.filter(|&seen| seen || frames == 1),
    })
}

pub(super) fn single_frame(path: &Path, frame: Option<usize>) -> Result<(), ImageError> {
    match frame {
        Some(index) if index != 0 => Err(ImageError::FrameOutOfRange {
            path: path.display().to_string(),
            index,
            count: 1,
        }),
        _ => Ok(()),
    }
}

pub fn read_summary_from_path(
    path: &Path,
    frame: Option<usize>,
) -> Result<HeaderSummary, ImageError> {
    if crate::svg::is_svg(path) {
        return crate::svg::summary_path(path, frame);
    }
    if crate::psd::is_psd(path) {
        single_frame(path, frame)?;
        return crate::psd::summary_path(path).map(|(_, summary)| summary);
    }
    if crate::raw_preview::is_raw(path) {
        single_frame(path, frame)?;
        return crate::raw_preview::summary_path(path).map(|(_, summary)| summary);
    }
    let format = DecodeFormat::from_path(path)?;
    if format == DecodeFormat::Tiff {
        return crate::tiff_pages::summary(path, frame.unwrap_or(0));
    }
    if format.is_icon() {
        return crate::icon::summary(path, format, frame);
    }
    single_frame(path, frame)?;
    if format == DecodeFormat::Qoi {
        return crate::qoi::summary_path(path).map(|(_, summary)| summary);
    }
    let (reader, source, format, trailing, _) = open_path_as(path, format)?;
    let (header, color, _) = guard::read_header_with(
        reader,
        &source,
        invalid_file(&source, format),
        trailing.orientation,
        false,
    )?;
    Ok(HeaderSummary {
        width: header.width,
        height: header.height,
        color_type: color_type_from(color),
    })
}

pub fn pnm_output_extension(path: &Path) -> &'static str {
    read_summary_from_path(path, None).map_or("pnm", |summary| summary.color_type.pnm_extension())
}
