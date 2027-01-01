use std::path::Path;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use iqleb_core::rich_content::PdfToDocxProgress;
use iqleb_core::{
    ConversionCancellation, ConvertOptions, ConvertReport, InputFormat, IqlebError, OutputCheck,
};

use crate::error::AppError;
use crate::inputs::saving::Destination;
use crate::known_outputs::KnownOutputs;

pub(crate) const PUBLISHED_FIELD: &str = "publishedPath";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub(crate) enum CheckLevel {
    Counts,
    Values,
    SampleExact,
    Structural,
}

impl CheckLevel {
    fn named(level: &str) -> Option<Self> {
        match level {
            "counts" => Some(CheckLevel::Counts),
            "values" => Some(CheckLevel::Values),
            "sample-exact" => Some(CheckLevel::SampleExact),
            "structural" => Some(CheckLevel::Structural),
            _ => None,
        }
    }
}

pub(crate) struct Published {
    pub(crate) report: ConvertReport,
    pub(crate) verification: Option<CheckLevel>,
    pub(crate) duration_ms: u64,
}

impl Published {
    pub(crate) fn since(started: Instant, report: ConvertReport) -> Self {
        Published {
            verification: report.verification.and_then(CheckLevel::named),
            duration_ms: (started.elapsed().as_millis() as u64).max(1),
            report,
        }
    }
}

pub(crate) fn record_kept(known: &KnownOutputs, error: &AppError) {
    if let Some(path) = error.fields.get(PUBLISHED_FIELD) {
        known.record(path.into());
    }
}

pub(crate) fn convert_reserved<'a>(
    input: &Path,
    output: impl Into<Destination<'a>>,
    options: &ConvertOptions,
    cancellation: &ConversionCancellation,
    progress: impl FnMut(iqleb_core::Progress),
) -> Result<ConvertReport, IqlebError> {
    let output = output.into();
    iqleb_core::convert_on_existing(
        input,
        output.path,
        options,
        output.on_existing,
        cancellation,
        progress,
    )
}

fn proved(
    input: &Path,
    output: &Path,
    options: &ConvertOptions,
    convert: impl FnOnce(&ConvertOptions) -> Result<ConvertReport, IqlebError>,
    checking: impl FnOnce(),
) -> Result<Published, AppError> {
    let started = Instant::now();
    let format = InputFormat::from_path(input).ok();
    let check = format.and_then(|format| iqleb_core::output_check(format, options.to));
    let options = ConvertOptions {
        verify_structure: options.verify_structure || check == Some(OutputCheck::Structure),
        image: options
            .image
            .with_verify(check == Some(OutputCheck::Pixels)),
        ..options.clone()
    };
    let mut report = convert(&options)?;
    if let (Some(format), Some(OutputCheck::Counts), true) = (format, check, report.rows > 0) {
        checking();
        iqleb_core::check_published(input, output, format, &options, report.rows).map_err(
            |error| {
                let mut kept = AppError::from(error);
                kept.fields
                    .insert(PUBLISHED_FIELD.to_owned(), output.display().to_string());
                kept
            },
        )?;
        report.verification.get_or_insert("counts");
    }
    Ok(Published::since(started, report))
}

pub(crate) fn convert_proved<'a>(
    input: &Path,
    output: impl Into<Destination<'a>>,
    options: &ConvertOptions,
    cancellation: &ConversionCancellation,
    progress: impl FnMut(iqleb_core::Progress),
    checking: impl FnOnce(),
) -> Result<Published, AppError> {
    let output = output.into();
    let convert =
        |options: &ConvertOptions| convert_reserved(input, output, options, cancellation, progress);
    proved(input, output.path, options, convert, checking)
}

pub(crate) fn convert_pdf_proved<'a>(
    input: &Path,
    output: impl Into<Destination<'a>>,
    options: &ConvertOptions,
    cancellation: &ConversionCancellation,
    progress: impl FnMut(PdfToDocxProgress),
) -> Result<Published, AppError> {
    let output = output.into();
    let started = Instant::now();
    let report = iqleb_core::convert_pdf_to_docx_on_existing(
        input,
        output.path,
        output.on_existing,
        true,
        options.image.strip_metadata(),
        cancellation,
        progress,
    )?;
    Ok(Published::since(started, report))
}

#[cfg(test)]
mod tests;
