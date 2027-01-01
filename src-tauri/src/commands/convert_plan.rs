use std::collections::HashMap;
use std::path::{Path, PathBuf};

use tauri::{Emitter, Manager};

use iqleb_core::{ConvertOptions, InputFormat, IqlebError, OutputFormat};

use crate::commands::batch::{run_registered, BatchFileOutcome, BatchSink};
use crate::commands::convert::ActiveConversions;
use crate::commands::extras::ConvertExtras;
use crate::commands::options::{
    parse_codec, parse_output_format, AudioArgs, DelimitedOutputArgs, DialectArgs, ImageArgs,
    PdfArgs,
};
use crate::error::AppError;
use crate::history::{Run, MIXED_TARGET};
use crate::inputs::ensure_single_input;
use crate::inputs::mirror::MirrorArgs;
use crate::inputs::saving::Saving;
use crate::known_outputs::KnownOutputs;

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub(crate) struct PlanItem {
    pub(crate) input: String,
    pub(crate) to: String,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub(crate) struct PlanFileStarted {
    operation_id: String,
    index: usize,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct PlanTemplate {
    pub(crate) codec: String,
    pub(crate) row_group_size: usize,
    pub(crate) dialect: DialectArgs,
    pub(crate) image: ImageArgs,
    pub(crate) delimited: Option<DelimitedOutputArgs>,
    pub(crate) pdf: Option<PdfArgs>,
    pub(crate) audio: Option<AudioArgs>,
    pub(crate) extras: ConvertExtras,
    pub(crate) jobs: usize,
}

pub(crate) fn batch_options(
    to: OutputFormat,
    codec: &str,
    row_group_size: usize,
    dialect: DialectArgs,
    image: ImageArgs,
    delimited: Option<DelimitedOutputArgs>,
    pdf: Option<PdfArgs>,
) -> Result<ConvertOptions, AppError> {
    Ok(ConvertOptions {
        to,
        codec: parse_codec(codec)?,
        row_group_size,
        csv: dialect.into_options()?,
        image: image.into_options()?,
        delimited: delimited.unwrap_or_default().into_options()?,
        pdf: pdf.unwrap_or_default().into_options()?,
        ..Default::default()
    })
}

fn item_target(item: &PlanItem) -> Result<OutputFormat, AppError> {
    let input = Path::new(&item.input);
    ensure_single_input(input)?;
    let to = parse_output_format(&item.to)?;
    let from = InputFormat::from_path(input).map_err(IqlebError::from)?;
    if iqleb_formats::allowed_outputs(from).contains(&to) {
        Ok(to)
    } else {
        Err(IqlebError::UnsupportedConversion { from, to }.into())
    }
}

fn target_token(item: &PlanItem) -> String {
    parse_output_format(&item.to).map_or_else(|_| item.to.to_lowercase(), |to| to.token().into())
}

pub(crate) fn plan_run(operation_id: &str, items: &[PlanItem], codec: &str) -> Run {
    let inputs: Vec<String> = items.iter().map(|item| item.input.clone()).collect();
    let mut tokens = items.iter().map(target_token);
    let first = tokens.next().unwrap_or_default();
    let token = if tokens.all(|token| token == first) {
        first
    } else {
        MIXED_TARGET.to_owned()
    };
    let parquet = items
        .iter()
        .any(|item| parse_output_format(&item.to).is_ok_and(|to| to == OutputFormat::Parquet));
    Run::start(
        operation_id,
        &inputs,
        &token,
        parquet.then(|| ("codec", codec.to_owned())),
    )
}

impl PlanTemplate {
    pub(crate) fn options_for(&self, to: OutputFormat) -> Result<ConvertOptions, AppError> {
        self.extras.clone().for_target(to).apply(ConvertOptions {
            parquet_jobs: Some(self.jobs),
            audio: self.audio.clone().unwrap_or_default().into_options()?,
            ..batch_options(
                to,
                &self.codec,
                self.row_group_size,
                self.dialect.clone(),
                self.image.clone(),
                self.delimited.clone(),
                self.pdf.clone(),
            )?
        })
    }

    pub(crate) fn convert(
        &self,
        items: &[PlanItem],
        saving: &Saving,
        mirror: Option<&MirrorArgs>,
        sink: &BatchSink,
        started: &(dyn Fn(usize) + Sync),
    ) -> Result<Vec<BatchFileOutcome>, AppError> {
        let mut options: Vec<(OutputFormat, Result<ConvertOptions, AppError>)> = Vec::new();
        let targets: Vec<(PathBuf, Result<OutputFormat, AppError>)> = items
            .iter()
            .map(|item| {
                let to = item_target(item).and_then(|to| {
                    let at = options
                        .iter()
                        .position(|(built, _)| *built == to)
                        .unwrap_or_else(|| {
                            options.push((to, self.options_for(to)));
                            options.len() - 1
                        });
                    options[at].1.as_ref().map(|_| to).map_err(Clone::clone)
                });
                (PathBuf::from(&item.input), to)
            })
            .collect();
        let chosen: HashMap<PathBuf, Option<OutputFormat>> = targets
            .iter()
            .map(|(input, to)| (input.clone(), to.as_ref().ok().copied()))
            .collect();
        let root = mirror.map(|mirror| Path::new(&mirror.root));
        let (reserved, _created) = saving.kept_targets(targets, root)?;
        let planned: Vec<_> = reserved
            .into_iter()
            .map(|(input, output)| {
                let to = chosen.get(&input).copied().flatten();
                ((input, output), to)
            })
            .enumerate()
            .collect();
        let refused = ConvertOptions::default();
        let outcomes =
            iqleb_core::map_conversions(&planned, self.jobs, |(index, ((input, output), to))| {
                let options = options
                    .iter()
                    .find(|(built, _)| Some(*built) == *to)
                    .and_then(|(_, built)| built.as_ref().ok())
                    .unwrap_or(&refused);
                if !sink.cancellation.is_cancelled() {
                    started(*index);
                }
                sink.convert(*index, input.display().to_string(), input, output, options)
            });
        if let Some(folder) = saving.folder().filter(|_| outcomes.iter().any(|o| o.ok)) {
            sink.known.record(folder.to_path_buf());
        }
        Ok(outcomes)
    }
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn convert_plan(
    app: tauri::AppHandle,
    items: Vec<PlanItem>,
    codec: String,
    row_group_size: usize,
    dialect: DialectArgs,
    image: ImageArgs,
    delimited: Option<DelimitedOutputArgs>,
    pdf: Option<PdfArgs>,
    audio: Option<AudioArgs>,
    mut extras: Option<ConvertExtras>,
    mirror: Option<MirrorArgs>,
    operation_id: String,
    named_after: Option<String>,
) -> Result<Vec<BatchFileOutcome>, AppError> {
    let saving = ConvertExtras::take_saving(&mut extras)
        .checked_for(&app)
        .await?;
    let template = PlanTemplate {
        codec,
        row_group_size,
        dialect,
        image,
        delimited,
        pdf,
        audio,
        extras: extras.unwrap_or_default(),
        jobs: std::thread::available_parallelism()
            .map(std::num::NonZeroUsize::get)
            .unwrap_or(1),
    };
    let inputs: Vec<String> = items.iter().map(|item| item.input.clone()).collect();
    crate::known_inputs::record_inputs(&app, &inputs);
    let run = plan_run(&operation_id, &items, &template.codec).named_after(named_after);
    let worker_app = app.clone();
    let started_id = operation_id.clone();
    let result = run_registered(
        &app.state::<ActiveConversions>(),
        &operation_id,
        move |cancellation| {
            let sink = BatchSink {
                known: &worker_app.state::<KnownOutputs>(),
                cancellation: &cancellation,
                emit: &|outcome| {
                    let _ = worker_app.emit("batch-file-done", outcome);
                },
            };
            template.convert(&items, &saving, mirror.as_ref(), &sink, &|index| {
                let started = PlanFileStarted {
                    operation_id: started_id.clone(),
                    index,
                };
                let _ = worker_app.emit("plan-file-started", started);
            })
        },
    )
    .await;
    crate::history::record(&app, run.finished_many(&result)).await;
    result
}

#[cfg(test)]
mod options_tests;
#[cfg(test)]
mod started_tests;
#[cfg(test)]
mod tests;
