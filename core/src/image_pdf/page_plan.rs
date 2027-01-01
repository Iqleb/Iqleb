use std::path::Path;

use serde::Serialize;

use super::layout;
use super::plan::{self, Frames};
use super::PdfPageOptions;
use crate::format::{Family, InputFormat, OutputFormat, SheetSelector};
use crate::IqlebError;

pub const MAX_PLANNED_PDF_PAGES: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct PdfPagePlacement {
    pub frame: usize,
    pub source_width_px: u32,
    pub source_height_px: u32,
    pub page_width_pt: f64,
    pub page_height_pt: f64,
    pub image_x_pt: f64,
    pub image_y_pt: f64,
    pub image_width_pt: f64,
    pub image_height_pt: f64,
    pub margin_pt: f64,
    pub scale: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct PdfPagePlan {
    pub pages: Vec<PdfPagePlacement>,
    pub total_pages: usize,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "ts-export", ts(as = "Option<bool>", optional))]
    pub truncated: bool,
}

pub fn plan_pdf_pages(
    input: &Path,
    pdf: PdfPageOptions,
    sheet: Option<&SheetSelector>,
) -> Result<PdfPagePlan, IqlebError> {
    plan_pages_within(input, pdf, sheet, crate::fanout::fanout_ceiling())
}

pub(super) fn plan_pages_within(
    input: &Path,
    pdf: PdfPageOptions,
    sheet: Option<&SheetSelector>,
    ceiling: usize,
) -> Result<PdfPagePlan, IqlebError> {
    let format = InputFormat::from_path(input)?;
    if format.family() != Family::Image {
        return Err(IqlebError::UnsupportedConversion {
            from: format,
            to: OutputFormat::Pdf,
        });
    }
    crate::read::refuse_empty_file(input)?;
    let output = input.with_extension(OutputFormat::Pdf.extension());
    let (parts, _) = plan::plan(
        &[input],
        &output,
        sheet,
        None,
        ceiling,
        iqleb_image::frame_count_from_headers,
    )?;
    let (first, total_pages) = match parts[0].frames {
        Frames::Every(count) => (0, count),
        Frames::One(index) => (index, 1),
    };
    let margin_pt = pdf.margin_points();
    let pages = (0..MAX_PLANNED_PDF_PAGES)
        .take(total_pages)
        .map(|offset| {
            let frame = first + offset;
            let found = iqleb_image::page_frame(input, frame)
                .map_err(|e| crate::image::map_error(input, &output, e))?;
            let size = (found.width, found.height);
            let placed = layout::place(size, layout::trusted_dpi(found.resolution), pdf);
            Ok(PdfPagePlacement {
                frame,
                source_width_px: found.width,
                source_height_px: found.height,
                page_width_pt: placed.page.width,
                page_height_pt: placed.page.height,
                image_x_pt: placed.image.x,
                image_y_pt: placed.image.y,
                image_width_pt: placed.image.width,
                image_height_pt: placed.image.height,
                margin_pt,
                scale: placed.scale,
            })
        })
        .collect::<Result<Vec<_>, IqlebError>>()?;
    Ok(PdfPagePlan {
        pages,
        total_pages,
        truncated: total_pages > MAX_PLANNED_PDF_PAGES,
    })
}
