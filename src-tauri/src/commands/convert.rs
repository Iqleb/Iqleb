use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

use serde::Serialize;
use tauri::{Emitter, Manager};

use iqleb_core::rich_content::{PdfToDocxProgress, PdfToDocxStage};
use iqleb_core::{
    ConversionCancellation, ConvertOptions, DocumentConversionReport, InputFormat, NoteDetail,
    OutputFormat,
};

use crate::commands::extras::{naming_column, ConvertExtras};
use crate::commands::options::{
    parse_codec, parse_output_format, AudioArgs, DelimitedOutputArgs, DialectArgs, ImageArgs,
    PdfArgs, VideoArgs,
};
use crate::error::{internal_error, AppError, AppErrorKind};
use crate::history::{codec_option, Run};
use crate::inputs::html_tables::Reading;
use crate::inputs::ReservedOutput;
use crate::known_outputs::KnownOutputs;
use crate::publish::{CheckLevel, Published};

const MAX_OPERATION_ID_BYTES: usize = 128;

#[derive(Default)]
pub(crate) struct ActiveConversions {
    inner: Mutex<HashMap<String, ConversionCancellation>>,
    preview: Mutex<Option<(String, ConversionCancellation)>>,
}

impl ActiveConversions {
    pub(super) fn validate_id(operation_id: &str) -> Result<(), AppError> {
        if operation_id.is_empty() || operation_id.len() > MAX_OPERATION_ID_BYTES {
            return Err(AppError::new(
                AppErrorKind::InvalidOperation,
                "The conversion operation identifier is missing or too long.",
                [("operationId", operation_id.to_owned())],
            ));
        }
        Ok(())
    }

    pub(super) fn register(
        &self,
        operation_id: &str,
        cancellation: ConversionCancellation,
    ) -> Result<(), AppError> {
        Self::validate_id(operation_id)?;
        let mut active = self
            .inner
            .lock()
            .map_err(|_| internal_error("the conversion cancellation registry is unavailable"))?;
        if active.contains_key(operation_id) {
            return Err(AppError::new(
                AppErrorKind::OperationInProgress,
                "A conversion with this operation identifier is already running.",
                [("operationId", operation_id.to_owned())],
            ));
        }
        if !active.is_empty() {
            return Err(AppError::new(
                AppErrorKind::ConversionRunning,
                "Another conversion is running. Wait for it to finish, then convert again.",
                [],
            ));
        }
        active.insert(operation_id.to_owned(), cancellation);
        drop(active);
        self.replace_preview(None);
        Ok(())
    }

    fn replace_preview(&self, next: Option<(String, ConversionCancellation)>) {
        if let Ok(mut preview) = self.preview.lock() {
            if let Some((_, earlier)) = std::mem::replace(&mut *preview, next) {
                earlier.cancel();
            }
        }
    }

    pub(super) fn start_preview(
        &self,
        operation_id: &str,
    ) -> Result<ConversionCancellation, AppError> {
        Self::validate_id(operation_id)?;
        let cancellation = ConversionCancellation::new();
        self.replace_preview(Some((operation_id.to_owned(), cancellation.clone())));
        Ok(cancellation)
    }

    pub(super) fn finish_preview(&self, operation_id: &str) {
        if let Ok(mut preview) = self.preview.lock() {
            preview.take_if(|(id, _)| id == operation_id);
        }
    }

    fn cancel_preview(&self, operation_id: &str) -> bool {
        self.preview.lock().is_ok_and(|preview| {
            preview
                .as_ref()
                .filter(|(id, _)| id == operation_id)
                .map(|(_, cancellation)| cancellation.cancel())
                .is_some()
        })
    }

    fn cancel(&self, operation_id: &str) -> Result<bool, AppError> {
        Self::validate_id(operation_id)?;
        let active = self
            .inner
            .lock()
            .map_err(|_| internal_error("the conversion cancellation registry is unavailable"))?;
        let Some(cancellation) = active.get(operation_id) else {
            return Ok(self.cancel_preview(operation_id));
        };
        cancellation.cancel();
        Ok(true)
    }

    pub(super) fn finish(&self, operation_id: &str) {
        if let Ok(mut active) = self.inner.lock() {
            active.remove(operation_id);
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(rename_all = "camelCase"))]
pub(crate) struct ConvertOutcome {
    rows: u64,
    pub(crate) input_bytes: u64,
    pub(crate) output_bytes: u64,
    pub(crate) output_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    document: Option<DocumentConversionReport>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) notes: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) note_details: Vec<NoteDetail>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) verification: Option<CheckLevel>,
    duration_ms: u64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    replaced: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(rename_all = "kebab-case"))]
pub(crate) enum ProgressStage {
    Checking,
    #[serde(untagged)]
    #[cfg_attr(feature = "ts-export", ts(untagged))]
    Document(PdfToDocxStage),
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(rename_all = "camelCase"))]
pub(crate) struct ProgressPayload {
    operation_id: String,
    rows: u64,
    percent: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stage: Option<ProgressStage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    completed_pages: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    total_pages: Option<usize>,
}

impl ConvertOutcome {
    pub(crate) fn published(published: Published, reserved: &ReservedOutput) -> Self {
        let report = published.report;
        ConvertOutcome {
            rows: report.rows,
            input_bytes: report.input_bytes,
            output_bytes: report.output_bytes,
            output_path: reserved.path().display().to_string(),
            document: report.document,
            notes: report.notes,
            note_details: report.note_details,
            verification: published.verification,
            duration_ms: published.duration_ms,
            replaced: reserved.replaces(),
        }
    }
}

impl ProgressPayload {
    pub(super) fn rows(operation_id: &str, progress: &iqleb_core::Progress) -> Self {
        let pages = progress.page_counts();
        ProgressPayload {
            operation_id: operation_id.to_owned(),
            rows: progress.rows,
            percent: progress.fraction().map(|fraction| fraction * 100.0),
            stage: None,
            completed_pages: pages.map(|(written, _)| written as usize),
            total_pages: pages.map(|(_, total)| total as usize),
        }
    }

    fn checking(operation_id: &str) -> Self {
        ProgressPayload {
            operation_id: operation_id.to_owned(),
            rows: 0,
            percent: None,
            stage: Some(ProgressStage::Checking),
            completed_pages: None,
            total_pages: None,
        }
    }
}

fn recorded_option(to: OutputFormat, codec: &str, pdf: &PdfArgs) -> Option<(&'static str, String)> {
    if pdf.whole_file(to) {
        Some(("mode", "combined".to_owned()))
    } else {
        codec_option(to, codec)
    }
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn convert_file(
    app: tauri::AppHandle,
    input: String,
    to: String,
    codec: String,
    row_group_size: usize,
    sheet: Option<String>,
    dialect: DialectArgs,
    image: ImageArgs,
    delimited: Option<DelimitedOutputArgs>,
    pdf: Option<PdfArgs>,
    audio: Option<AudioArgs>,
    video: Option<VideoArgs>,
    mut extras: Option<ConvertExtras>,
    operation_id: String,
) -> Result<ConvertOutcome, AppError> {
    ActiveConversions::validate_id(&operation_id)?;
    let saving = ConvertExtras::take_saving(&mut extras)
        .checked_for(&app)
        .await?;
    let to = parse_output_format(&to)?;
    let input_path = PathBuf::from(&input);
    let format = InputFormat::from_path(&input_path)
        .map_err(iqleb_core::IqlebError::from)
        .map_err(AppError::from)?;
    let is_pdf_to_docx = format == InputFormat::Pdf && to == OutputFormat::Docx;
    let delimited = delimited.unwrap_or_default().into_options()?;
    let pdf = pdf.unwrap_or_default();
    let recorded = recorded_option(to, &codec, &pdf);
    let options = extras.unwrap_or_default().apply_for(
        &input_path,
        ConvertOptions {
            to,
            codec: parse_codec(&codec)?,
            row_group_size,
            parquet_jobs: None,
            sheet: pdf.selector(to, sheet),
            csv: dialect.into_options()?,
            image: image.into_options()?,
            delimited,
            pdf: pdf.into_options()?,
            audio: audio.unwrap_or_default().into_options()?,
            video: video.unwrap_or_default().into_selection(),
            ..Default::default()
        },
    )?;

    let cancellation = ConversionCancellation::new();
    app.state::<ActiveConversions>()
        .register(&operation_id, cancellation.clone())?;
    crate::known_inputs::record_inputs(&app, std::slice::from_ref(&input));
    let run = Run::start(
        &operation_id,
        std::slice::from_ref(&input),
        to.token(),
        recorded,
    );

    let worker_app = app.clone();
    let worker_operation_id = operation_id.clone();
    let joined = tauri::async_runtime::spawn_blocking(move || {
        crate::inputs::ensure_single_input(&input_path)?;
        let reading = Reading::for_target(&input_path, to)?;
        let reserved = saving.single(&input_path, to)?;
        let published = if is_pdf_to_docx {
            crate::publish::convert_pdf_proved(
                &input_path,
                &reserved,
                &options,
                &cancellation,
                |progress: PdfToDocxProgress| {
                    let _ = worker_app.emit(
                        "convert-progress",
                        ProgressPayload {
                            operation_id: worker_operation_id.clone(),
                            rows: progress.completed_pages as u64,
                            percent: progress.fraction().map(|fraction| fraction * 100.0),
                            stage: Some(ProgressStage::Document(progress.stage)),
                            completed_pages: Some(progress.completed_pages),
                            total_pages: progress.total_pages,
                        },
                    );
                },
            )
        } else {
            crate::publish::convert_proved(
                reading.path(),
                &reserved,
                &options,
                &cancellation,
                |progress| {
                    let _ = worker_app.emit(
                        "convert-progress",
                        ProgressPayload::rows(&worker_operation_id, &progress),
                    );
                },
                || {
                    let _ = worker_app.emit(
                        "convert-progress",
                        ProgressPayload::checking(&worker_operation_id),
                    );
                },
            )
        }
        .inspect_err(|error| {
            crate::publish::record_kept(&worker_app.state::<KnownOutputs>(), error)
        })
        .map_err(|error| naming_column(reading.naming_input(error), &options.csv.column_types))?;

        worker_app
            .state::<KnownOutputs>()
            .record(reserved.path().to_path_buf());

        Ok(ConvertOutcome::published(published, &reserved))
    })
    .await;

    app.state::<ActiveConversions>().finish(&operation_id);
    let result = joined.map_err(internal_error).and_then(|result| result);
    crate::history::record(&app, run.finished_one(&result)).await;
    result
}

#[tauri::command]
pub(crate) fn cancel_conversion(
    active: tauri::State<'_, ActiveConversions>,
    operation_id: String,
) -> Result<bool, AppError> {
    active.cancel(&operation_id)
}

#[cfg(test)]
mod tests;
