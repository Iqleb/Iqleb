use std::path::{Path, PathBuf};

use tauri::{Emitter, Manager};

use iqleb_core::{ConvertOptions, CsvOptions, SheetSelector};

use crate::commands::batch::{run_registered, BatchFileOutcome, BatchSink};
use crate::commands::convert::ActiveConversions;
use crate::commands::extras::ConvertExtras;
use crate::commands::options::{
    parse_codec, parse_output_format, DelimitedOutputArgs, ImageArgs, PdfArgs,
};
use crate::error::{ensure_fanout_within_ceiling, ensure_has_sheets, AppError};
use crate::history::Run;
use crate::inputs::html_tables::Reading;
use crate::inputs::saving::Saving;
use crate::inputs::Reservation;
use crate::known_outputs::KnownOutputs;

const SHARED_ARCHIVE_MIN_PARTS: usize = 64;

fn convert_planned(
    input: &Path,
    planned: &[(usize, String, Reservation)],
    jobs: usize,
    template: &ConvertOptions,
    sink: &BatchSink,
) -> Vec<BatchFileOutcome> {
    let mut shared = iqleb_core::share_archives(&[]);
    let mut sqlite = Vec::new();
    if planned.len() >= SHARED_ARCHIVE_MIN_PARTS {
        shared.share(&[input.to_path_buf()]);
        sqlite.push(input.to_path_buf());
    }
    if planned.len() >= 2 {
        shared.share_workbooks(&[input.to_path_buf()]);
    }
    let _sqlite = iqleb_core::share_sqlite(&sqlite);
    let emit = |outcome: &BatchFileOutcome| (sink.emit)(&outcome.clone().skip_blank_sheet());
    let skipping = BatchSink {
        known: sink.known,
        cancellation: sink.cancellation,
        emit: &emit,
    };
    let outcomes = iqleb_core::map_conversions(planned, jobs, |(index, sheet, output)| {
        let options = ConvertOptions {
            sheet: Some(SheetSelector::Name(sheet.clone())),
            ..template.clone()
        };
        skipping.convert(*index, sheet.clone(), input, output, &options)
    });
    if outcomes.iter().any(BatchFileOutcome::converted) {
        outcomes
            .into_iter()
            .map(BatchFileOutcome::skip_blank_sheet)
            .collect()
    } else {
        outcomes
    }
}

pub(crate) fn planned_labels(
    input: &Path,
    to: iqleb_core::OutputFormat,
) -> Result<Vec<String>, AppError> {
    let reading = Reading::for_target(input, to)?;
    sheet_labels(reading.path()).map_err(|error| reading.naming_input(error))
}

fn sheet_labels(input: &Path) -> Result<Vec<String>, AppError> {
    crate::inputs::ensure_single_input(input)?;
    let listed = iqleb_core::sheets(input).map_err(AppError::from)?;
    if let Some(error) = iqleb_core::no_cell_sheets_error(input, &listed) {
        return Err(error.into());
    }
    let sheets: Vec<String> = listed
        .into_iter()
        .filter(|sheet| sheet.kind.holds_cells())
        .map(|sheet| sheet.name)
        .collect();
    ensure_has_sheets(input, sheets.len())?;
    ensure_fanout_within_ceiling(input, sheets.len())?;
    Ok(sheets)
}

fn plan_sheets(
    input: &Path,
    to: iqleb_core::OutputFormat,
    saving: &Saving,
) -> Result<Vec<(usize, String, Reservation)>, AppError> {
    saving.fanout(input, &planned_labels(input, to)?, to)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn convert_sheets(
    app: tauri::AppHandle,
    input: String,
    to: String,
    codec: String,
    row_group_size: usize,
    image: ImageArgs,
    delimited: Option<DelimitedOutputArgs>,
    pdf: Option<PdfArgs>,
    mut extras: Option<ConvertExtras>,
    operation_id: String,
) -> Result<Vec<BatchFileOutcome>, AppError> {
    let to = parse_output_format(&to)?;
    let saving = ConvertExtras::take_saving(&mut extras)
        .checked_for(&app)
        .await?;
    let codec = parse_codec(&codec)?;
    let image = image.into_options()?;
    let delimited = delimited.unwrap_or_default().into_options()?;
    let pdf = pdf.unwrap_or_default().into_options()?;

    crate::known_inputs::record_inputs(&app, std::slice::from_ref(&input));
    let run = Run::start(
        &operation_id,
        std::slice::from_ref(&input),
        to.token(),
        [("mode", "sheets".into())],
    );
    let worker_app = app.clone();
    let result = run_registered(
        &app.state::<ActiveConversions>(),
        &operation_id,
        move |cancellation| {
            let input = PathBuf::from(input);
            let planned = plan_sheets(&input, to, &saving)?;
            let reading = Reading::for_target(&input, to)?;

            let jobs = std::thread::available_parallelism()
                .map(std::num::NonZeroUsize::get)
                .unwrap_or(1);
            let template = extras.unwrap_or_default().apply(ConvertOptions {
                to,
                codec,
                row_group_size,
                parquet_jobs: Some(jobs),
                sheet: None,
                csv: CsvOptions::default(),
                image,
                delimited,
                pdf,
                ..Default::default()
            })?;
            let sink = BatchSink {
                known: &worker_app.state::<KnownOutputs>(),
                cancellation: &cancellation,
                emit: &|outcome| {
                    let _ =
                        worker_app.emit("batch-file-done", outcome.clone().naming_input(&reading));
                },
            };
            Ok(
                convert_planned(reading.path(), &planned, jobs, &template, &sink)
                    .into_iter()
                    .map(|outcome| outcome.naming_input(&reading))
                    .collect(),
            )
        },
    )
    .await;
    crate::history::record(&app, run.finished_many(&result)).await;
    result
}

#[cfg(test)]
mod tests;
