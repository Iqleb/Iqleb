use std::path::PathBuf;

use iqleb_core::{ConversionCancellation, ConvertOptions, OutputFormat};

use crate::commands::options::PdfArgs;
use crate::error::{internal_error, AppError};

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub(crate) struct PdfPageEstimate {
    pages: usize,
    max_pages: usize,
}

#[tauri::command]
pub(crate) async fn estimate_pdf_pages(
    input: String,
    sheet: Option<String>,
    pdf: Option<PdfArgs>,
) -> Result<PdfPageEstimate, AppError> {
    let pdf = pdf.unwrap_or_default();
    let options = ConvertOptions {
        to: OutputFormat::Pdf,
        sheet: pdf.selector(OutputFormat::Pdf, sheet),
        pdf: pdf.into_options()?,
        ..Default::default()
    };
    let input = PathBuf::from(input);
    tauri::async_runtime::spawn_blocking(move || {
        crate::inputs::ensure_single_input(&input)?;
        iqleb_core::estimate_table_pdf_pages(&input, &options, &ConversionCancellation::new())
            .map(|pages| PdfPageEstimate {
                pages,
                max_pages: iqleb_core::MAX_TABLE_PDF_PAGES,
            })
            .map_err(AppError::from)
    })
    .await
    .map_err(internal_error)?
}
