use std::path::{Path, PathBuf};

use tauri::{Emitter, Manager};

use iqleb_core::font::FontFormat;
use iqleb_core::{ConversionCancellation, ConvertOptions, InputFormat, IqlebError, OutputFormat};

use crate::commands::batch::{convert_fanout, run_registered, BatchFileOutcome, BatchSink};
use crate::commands::convert::ActiveConversions;
use crate::commands::extras::ConvertExtras;
use crate::commands::options::parse_output_format;
use crate::error::{ensure_fanout_within_ceiling, ensure_nonempty, AppError, AppErrorKind};
use crate::history::Run;
use crate::inputs::saving::Saving;
use crate::inputs::Reservation;
use crate::known_outputs::KnownOutputs;

fn convert_planned(
    input: &Path,
    planned: &[(usize, String, Reservation)],
    jobs: usize,
    template: &ConvertOptions,
    sink: &BatchSink,
    keep_partial: bool,
) -> Vec<BatchFileOutcome> {
    let rolled_back = AppError::new(
        AppErrorKind::MemberRolledBack,
        "Removed because a later font failed or the run was cancelled.",
        [],
    );
    convert_fanout(
        input,
        planned,
        jobs,
        template,
        sink,
        keep_partial,
        &rolled_back,
    )
}

fn ensure_member_target(input: &Path, to: OutputFormat) -> Result<(), AppError> {
    let format = InputFormat::from_path(input).map_err(|e| AppError::from(IqlebError::from(e)))?;
    if matches!(format, InputFormat::Ttc | InputFormat::Otc)
        && FontFormat::from_output(to).is_some()
    {
        return Ok(());
    }
    Err(IqlebError::UnsupportedConversion { from: format, to }.into())
}

pub(crate) fn member_labels(
    input: &Path,
    to: OutputFormat,
    cancellation: &ConversionCancellation,
) -> Result<Vec<String>, AppError> {
    crate::inputs::ensure_single_input(input)?;
    ensure_member_target(input, to)?;
    let count = iqleb_core::font::member_count(input).map_err(AppError::from)?;
    ensure_nonempty(input, count)?;
    ensure_fanout_within_ceiling(input, count)?;
    if cancellation.is_cancelled() {
        return Err(IqlebError::Cancelled {
            path: input.display().to_string(),
            stage: "plan",
        }
        .into());
    }

    let width = count.to_string().len().max(3);
    Ok((1..=count)
        .map(|number| format!("{number:0width$}"))
        .collect())
}

pub(crate) fn plan_members(
    input: &Path,
    to: OutputFormat,
    cancellation: &ConversionCancellation,
    saving: &Saving,
) -> Result<Vec<(usize, String, Reservation)>, AppError> {
    saving.fanout(input, &member_labels(input, to, cancellation)?, to)
}

#[tauri::command]
pub(crate) async fn convert_members(
    app: tauri::AppHandle,
    input: String,
    to: String,
    keep_partial: bool,
    mut extras: Option<ConvertExtras>,
    operation_id: String,
) -> Result<Vec<BatchFileOutcome>, AppError> {
    let to = parse_output_format(&to)?;
    let saving = ConvertExtras::take_saving(&mut extras)
        .checked_for(&app)
        .await?;

    crate::known_inputs::record_inputs(&app, std::slice::from_ref(&input));
    let run = Run::start(
        &operation_id,
        std::slice::from_ref(&input),
        to.token(),
        [("mode", "members".into())],
    );
    let worker_app = app.clone();
    let result = run_registered(
        &app.state::<ActiveConversions>(),
        &operation_id,
        move |cancellation| {
            let input = PathBuf::from(input);
            let planned = plan_members(&input, to, &cancellation, &saving)?;

            let jobs = std::thread::available_parallelism()
                .map(std::num::NonZeroUsize::get)
                .unwrap_or(1);
            let template = extras.unwrap_or_default().apply(ConvertOptions {
                to,
                ..Default::default()
            })?;
            let sink = BatchSink {
                known: &worker_app.state::<KnownOutputs>(),
                cancellation: &cancellation,
                emit: &|outcome| {
                    let _ = worker_app.emit("batch-file-done", outcome);
                },
            };
            Ok(convert_planned(
                &input,
                &planned,
                jobs,
                &template,
                &sink,
                keep_partial,
            ))
        },
    )
    .await;
    crate::history::record(&app, run.finished_many(&result)).await;
    result
}

#[cfg(test)]
mod tests;
