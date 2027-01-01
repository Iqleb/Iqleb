use std::path::{Path, PathBuf};

use tauri::{Emitter, Manager};

use iqleb_core::{ConvertOptions, SheetSelector};

use crate::commands::batch::{run_registered, BatchFileOutcome, BatchSink};
use crate::commands::convert::ActiveConversions;
use crate::commands::extras::ConvertExtras;
use crate::commands::options::{parse_codec, parse_output_format, ImageArgs};
use crate::error::{
    ensure_fanout_bytes_within_ceiling, ensure_fanout_within_ceiling, ensure_nonempty, AppError,
};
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
) -> Vec<BatchFileOutcome> {
    iqleb_core::map_frames(
        planned,
        jobs,
        |_| Some(input),
        |(index, label, output)| {
            let options = ConvertOptions {
                sheet: Some(SheetSelector::Index(*index)),
                ..template.clone()
            };
            sink.convert(*index, label.clone(), input, output, &options)
        },
    )
}

pub(crate) fn frame_labels(
    input: &Path,
    to: iqleb_core::OutputFormat,
) -> Result<Vec<String>, AppError> {
    crate::inputs::ensure_single_input(input)?;
    let count = iqleb_core::frame_count(input).map_err(AppError::from)?;
    ensure_nonempty(input, count)?;
    ensure_fanout_within_ceiling(input, count)?;
    ensure_fanout_bytes_within_ceiling(input, count, to)?;

    Ok((1..=count).map(|i| i.to_string()).collect())
}

fn plan_frames(
    input: &Path,
    to: iqleb_core::OutputFormat,
    saving: &Saving,
) -> Result<Vec<(usize, String, Reservation)>, AppError> {
    saving.fanout(input, &frame_labels(input, to)?, to)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn convert_frames(
    app: tauri::AppHandle,
    input: String,
    to: String,
    codec: String,
    row_group_size: usize,
    image: ImageArgs,
    mut extras: Option<ConvertExtras>,
    operation_id: String,
) -> Result<Vec<BatchFileOutcome>, AppError> {
    let to = parse_output_format(&to)?;
    let saving = ConvertExtras::take_saving(&mut extras)
        .checked_for(&app)
        .await?;
    let codec = parse_codec(&codec)?;
    let image = image.into_options()?;

    crate::known_inputs::record_inputs(&app, std::slice::from_ref(&input));
    let run = Run::start(
        &operation_id,
        std::slice::from_ref(&input),
        to.token(),
        [("mode", "frames".into())],
    );
    let worker_app = app.clone();
    let result = run_registered(
        &app.state::<ActiveConversions>(),
        &operation_id,
        move |cancellation| {
            let input = PathBuf::from(input);
            let planned = plan_frames(&input, to, &saving)?;

            let jobs = std::thread::available_parallelism()
                .map(std::num::NonZeroUsize::get)
                .unwrap_or(1);
            let template = extras.unwrap_or_default().apply(ConvertOptions {
                to,
                codec,
                row_group_size,
                parquet_jobs: Some(jobs),
                image,
                ..Default::default()
            })?;
            let sink = BatchSink {
                known: &worker_app.state::<KnownOutputs>(),
                cancellation: &cancellation,
                emit: &|outcome| {
                    let _ = worker_app.emit("batch-file-done", outcome);
                },
            };
            Ok(convert_planned(&input, &planned, jobs, &template, &sink))
        },
    )
    .await;
    crate::history::record(&app, run.finished_many(&result)).await;
    result
}

#[cfg(test)]
mod tests;
