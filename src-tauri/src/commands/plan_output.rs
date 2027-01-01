use std::path::PathBuf;

use tauri::Manager;

use iqleb_core::{ConversionCancellation, OutputFormat};

use crate::commands::convert_frames::frame_labels;
use crate::commands::convert_members::member_labels;
use crate::commands::convert_sheets::planned_labels;
use crate::commands::convert_slides::slide_labels;
use crate::commands::options::parse_output_format;
use crate::error::{internal_error, AppError};
use crate::inputs::saving::{PlannedOutput, SavingArgs};
use crate::known_folders::KnownFolders;

#[derive(Debug, Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(rename_all = "lowercase"))]
pub(crate) enum PlanMode {
    Files,
    Sheets,
    Frames,
    Slides,
    Members,
    Combined,
}

#[tauri::command]
pub(crate) async fn plan_output(
    app: tauri::AppHandle,
    inputs: Vec<String>,
    to: String,
    mode: PlanMode,
    saving: Option<SavingArgs>,
) -> Result<Vec<PlannedOutput>, AppError> {
    let to = parse_output_format(&to)?;
    tauri::async_runtime::spawn_blocking(move || {
        plan(&app.state::<KnownFolders>(), inputs, to, mode, saving)
    })
    .await
    .map_err(internal_error)?
}

fn plan(
    known: &KnownFolders,
    inputs: Vec<String>,
    to: OutputFormat,
    mode: PlanMode,
    saving: Option<SavingArgs>,
) -> Result<Vec<PlannedOutput>, AppError> {
    let saving = saving.unwrap_or_default().checked(known)?;
    let first = || {
        inputs
            .first()
            .map(PathBuf::from)
            .ok_or_else(|| internal_error("a plan needs at least one input"))
    };
    let cancellation = ConversionCancellation::new();
    let labels = match mode {
        PlanMode::Files => return saving.plan_files(inputs, to),
        PlanMode::Combined => {
            let inputs: Vec<PathBuf> = inputs.iter().map(PathBuf::from).collect();
            return saving.plan_combined(&inputs);
        }
        PlanMode::Sheets => planned_labels(&first()?, to)?,
        PlanMode::Frames => frame_labels(&first()?, to)?,
        PlanMode::Slides => slide_labels(&first()?, to, &cancellation)?,
        PlanMode::Members => member_labels(&first()?, to, &cancellation)?,
    };
    saving.plan_sheets(&first()?, &labels, to)
}

#[cfg(test)]
mod tests;
