use std::path::PathBuf;

use tauri::{Emitter, Manager};

use iqleb_core::{ConversionCancellation, ConvertOptions, OutputFormat, Progress};

use crate::commands::convert::{ActiveConversions, ConvertOutcome, ProgressPayload};
use crate::commands::extras::ConvertExtras;
use crate::commands::options::{ImageArgs, PdfArgs};
use crate::error::{internal_error, AppError};
use crate::history::Run;
use crate::inputs::saving::{Destination, Saving};
use crate::known_outputs::KnownOutputs;

fn combine_into_pdf(
    inputs: &[PathBuf],
    options: &ConvertOptions,
    saving: &Saving,
    known: &KnownOutputs,
    cancellation: &ConversionCancellation,
    progress: impl FnMut(Progress),
) -> Result<ConvertOutcome, AppError> {
    for input in inputs {
        crate::inputs::ensure_single_input(input)?;
    }
    let reserved = saving.combined(inputs)?;
    let output = reserved.path();
    let started = std::time::Instant::now();
    let report = iqleb_core::convert_images_to_pdf(
        inputs,
        output,
        options,
        Destination::from(&reserved).on_existing,
        cancellation,
        progress,
    )
    .map_err(AppError::from)?;
    known.record(output.to_path_buf());
    if let Some(folder) = saving.folder() {
        known.record(folder.to_path_buf());
    }
    Ok(ConvertOutcome::published(
        crate::publish::Published::since(started, report),
        &reserved,
    ))
}

#[tauri::command]
pub(crate) async fn convert_combined_pdf(
    app: tauri::AppHandle,
    inputs: Vec<String>,
    image: ImageArgs,
    pdf: PdfArgs,
    mut extras: Option<ConvertExtras>,
    operation_id: String,
    named_after: Option<String>,
) -> Result<ConvertOutcome, AppError> {
    ActiveConversions::validate_id(&operation_id)?;
    let saving = ConvertExtras::take_saving(&mut extras)
        .checked_for(&app)
        .await?;
    let options = extras.unwrap_or_default().apply(ConvertOptions {
        to: OutputFormat::Pdf,
        sheet: pdf.selector(OutputFormat::Pdf, None),
        image: image.into_options()?,
        pdf: pdf.into_options()?,
        ..ConvertOptions::default()
    })?;

    let cancellation = ConversionCancellation::new();
    app.state::<ActiveConversions>()
        .register(&operation_id, cancellation.clone())?;
    crate::known_inputs::record_inputs(&app, &inputs);
    let run = Run::start(&operation_id, &inputs, "pdf", [("mode", "combined".into())])
        .named_after(named_after);
    let inputs: Vec<PathBuf> = inputs.into_iter().map(PathBuf::from).collect();

    let worker_app = app.clone();
    let worker_operation_id = operation_id.clone();
    let joined = tauri::async_runtime::spawn_blocking(move || {
        combine_into_pdf(
            &inputs,
            &options,
            &saving,
            &worker_app.state::<KnownOutputs>(),
            &cancellation,
            |progress| {
                let _ = worker_app.emit(
                    "convert-progress",
                    ProgressPayload::rows(&worker_operation_id, &progress),
                );
            },
        )
    })
    .await;

    app.state::<ActiveConversions>().finish(&operation_id);
    let result = joined.map_err(internal_error).and_then(|result| result);
    crate::history::record(&app, run.finished_one(&result)).await;
    result
}

#[cfg(test)]
mod tests;
