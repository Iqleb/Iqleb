use std::path::Path;

use image::metadata::Orientation;

use super::open::{invalid_file, open_path_as};
use crate::guard;
use crate::resolution::read_resolution_as;
use crate::{DecodeFormat, ImageError, Resolution, SVG_DPI};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageFrame {
    pub width: u32,
    pub height: u32,
    pub resolution: Option<Resolution>,
}

impl PageFrame {
    pub(crate) fn oriented(
        (width, height): (u32, u32),
        resolution: Option<Resolution>,
        orientation: Orientation,
    ) -> Self {
        let turned = matches!(
            orientation,
            Orientation::Rotate90
                | Orientation::Rotate270
                | Orientation::Rotate90FlipH
                | Orientation::Rotate270FlipH
        );
        let (width, height) = if turned {
            (height, width)
        } else {
            (width, height)
        };
        PageFrame {
            width,
            height,
            resolution: resolution.map(|found| found.oriented(orientation)),
        }
    }
}

pub fn page_frame(path: &Path, index: usize) -> Result<PageFrame, ImageError> {
    let upright = |header: guard::ImageHeader, resolution| PageFrame {
        width: header.width,
        height: header.height,
        resolution,
    };
    if crate::svg::is_svg(path) {
        let resolution = Resolution {
            x: SVG_DPI,
            y: SVG_DPI,
        };
        return crate::svg::header_path(path).map(|header| upright(header, Some(resolution)));
    }
    if crate::psd::is_psd(path) {
        return crate::psd::header_path(path).map(|header| upright(header, None));
    }
    if crate::raw_preview::is_raw(path) {
        let (header, orientation) = crate::raw_preview::oriented_header_path(path)?;
        return Ok(PageFrame::oriented(
            (header.width, header.height),
            None,
            orientation,
        ));
    }
    let format = DecodeFormat::from_path(path)?;
    if format == DecodeFormat::Tiff {
        return crate::tiff_pages::page_frame(path, index);
    }
    if format == DecodeFormat::Qoi {
        return crate::qoi::header_path(path).map(|header| upright(header, None));
    }
    if format.is_icon() {
        let (width, height) = crate::icon::frame_size(path, format, index)?;
        return Ok(PageFrame {
            width,
            height,
            resolution: None,
        });
    }
    let (reader, source, format, trailing, _) = open_path_as(path, format)?;
    let (header, _, orientation) = guard::read_header_with(
        reader,
        &source,
        invalid_file(&source, format),
        trailing.orientation,
        false,
    )?;
    Ok(PageFrame::oriented(
        (header.width, header.height),
        read_resolution_as(path, format, 0),
        orientation,
    ))
}
