use std::path::PathBuf;

use iqleb_core::{OutputFormat, PdfPagePlan, SheetSelector};

use crate::commands::options::PdfArgs;
use crate::error::{internal_error, AppError};

#[tauri::command]
pub(crate) async fn plan_pdf_pages(
    input: String,
    pdf: Option<PdfArgs>,
    sheet: Option<String>,
) -> Result<PdfPagePlan, AppError> {
    let pdf = pdf.unwrap_or_default();
    let selector = match pdf.selector(OutputFormat::Pdf, sheet) {
        Some(SheetSelector::Name(name)) => Some(
            name.parse()
                .map_or(SheetSelector::Name(name), SheetSelector::Index),
        ),
        other => other,
    };
    let options = pdf.into_options()?;
    let input = PathBuf::from(input);
    tauri::async_runtime::spawn_blocking(move || {
        crate::inputs::ensure_single_input(&input)?;
        iqleb_core::plan_pdf_pages(&input, options, selector.as_ref()).map_err(AppError::from)
    })
    .await
    .map_err(internal_error)?
}

#[cfg(test)]
mod tests;
