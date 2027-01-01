use std::path::{Path, PathBuf};

use tauri::{Emitter, Manager};

use iqleb_core::{
    ConversionCancellation, ConvertOptions, FanoutPart, InputFormat, IqlebError, OutputFormat,
};

use crate::commands::batch::{convert_fanout, run_registered, BatchFileOutcome, BatchSink};
use crate::commands::convert::ActiveConversions;
use crate::commands::extras::ConvertExtras;
use crate::commands::options::{parse_output_format, ImageArgs};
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
        AppErrorKind::SlideRolledBack,
        "Removed because a later slide failed or the run was cancelled.",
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

fn ensure_slide_target(input: &Path, to: OutputFormat) -> Result<(), AppError> {
    let format = InputFormat::from_path(input).map_err(|e| AppError::from(IqlebError::from(e)))?;
    if matches!(format, InputFormat::Pptx | InputFormat::Odp)
        && matches!(to, OutputFormat::Png | OutputFormat::Jpeg)
    {
        return Ok(());
    }
    Err(IqlebError::UnsupportedConversion { from: format, to }.into())
}

pub(crate) fn slide_labels(
    input: &Path,
    to: OutputFormat,
    cancellation: &ConversionCancellation,
) -> Result<Vec<String>, AppError> {
    crate::inputs::ensure_single_input(input)?;
    ensure_slide_target(input, to)?;
    let plan = iqleb_core::plan_deck_images(input, None, cancellation).map_err(AppError::from)?;
    ensure_nonempty(input, plan.slides)?;
    ensure_fanout_within_ceiling(input, plan.slides)?;
    iqleb_core::check_deck_fanout_bytes(&plan, to).map_err(|refusal| {
        AppError::new(
            AppErrorKind::FanoutOverCeiling,
            iqleb_core::fanout_bytes_message(input, plan.slides, FanoutPart::Slide, &refusal),
            [
                ("path", input.display().to_string()),
                ("count", plan.slides.to_string()),
                ("ceiling", refusal.ceiling.to_string()),
                ("bytes", refusal.bytes.to_string()),
                ("unit", "bytes".to_string()),
            ],
        )
    })?;

    let width = plan.slides.to_string().len().max(3);
    Ok((1..=plan.slides)
        .map(|number| format!("{number:0width$}"))
        .collect())
}

pub(crate) fn plan_slides(
    input: &Path,
    to: OutputFormat,
    cancellation: &ConversionCancellation,
    saving: &Saving,
) -> Result<Vec<(usize, String, Reservation)>, AppError> {
    saving.fanout(input, &slide_labels(input, to, cancellation)?, to)
}

#[tauri::command]
pub(crate) async fn convert_slides(
    app: tauri::AppHandle,
    input: String,
    to: String,
    image: ImageArgs,
    keep_partial: bool,
    mut extras: Option<ConvertExtras>,
    operation_id: String,
) -> Result<Vec<BatchFileOutcome>, AppError> {
    let to = parse_output_format(&to)?;
    let saving = ConvertExtras::take_saving(&mut extras)
        .checked_for(&app)
        .await?;
    let image = image.into_options()?;

    crate::known_inputs::record_inputs(&app, std::slice::from_ref(&input));
    let run = Run::start(
        &operation_id,
        std::slice::from_ref(&input),
        to.token(),
        [("mode", "slides".into())],
    );
    let worker_app = app.clone();
    let result = run_registered(
        &app.state::<ActiveConversions>(),
        &operation_id,
        move |cancellation| {
            let input = PathBuf::from(input);
            let planned = plan_slides(&input, to, &cancellation, &saving)?;

            let jobs = std::thread::available_parallelism()
                .map(std::num::NonZeroUsize::get)
                .unwrap_or(1);
            let template = extras.unwrap_or_default().apply(ConvertOptions {
                to,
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
