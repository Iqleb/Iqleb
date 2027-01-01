use std::path::{Path, PathBuf};

use tauri::{Emitter, Manager};

use iqleb_core::{ConversionCancellation, OutputFormat, Progress, SplitPlan};

use crate::commands::convert::{ActiveConversions, ProgressPayload};
use crate::commands::extras::{declared_types, naming_column, ColumnTypeArg, SplitArg};
use crate::commands::options::{parse_sheet, DialectArgs};
use crate::error::{internal_error, AppError};
use crate::inputs::html_tables::Reading;

struct SplitRequest {
    sheet: Option<String>,
    dialect: DialectArgs,
    column_types: Option<Vec<ColumnTypeArg>>,
    split: SplitArg,
}

fn planned(
    input: &Path,
    request: SplitRequest,
    cancellation: &ConversionCancellation,
    progress: impl FnMut(Progress),
) -> Result<SplitPlan, AppError> {
    crate::inputs::ensure_single_input(input)?;
    let mut csv = request.dialect.into_options()?;
    csv.column_types = declared_types(request.column_types, input, &csv)?;
    let reading = Reading::for_target(input, OutputFormat::Xlsx)?;
    iqleb_core::plan_split(
        reading.path(),
        parse_sheet(request.sheet).as_ref(),
        &csv,
        &request.split.into_split(),
        cancellation,
        progress,
    )
    .map_err(|error| naming_column(reading.naming_input(error.into()), &csv.column_types))
}

#[tauri::command]
pub(crate) async fn plan_split(
    app: tauri::AppHandle,
    input: String,
    sheet: Option<String>,
    dialect: DialectArgs,
    column_types: Option<Vec<ColumnTypeArg>>,
    split: SplitArg,
    operation_id: String,
) -> Result<SplitPlan, AppError> {
    let cancellation = app
        .state::<ActiveConversions>()
        .start_preview(&operation_id)?;
    let request = SplitRequest {
        sheet,
        dialect,
        column_types,
        split,
    };
    let worker_app = app.clone();
    let worker_operation_id = operation_id.clone();
    let joined = tauri::async_runtime::spawn_blocking(move || {
        planned(&PathBuf::from(input), request, &cancellation, |progress| {
            let _ = worker_app.emit(
                "convert-progress",
                ProgressPayload::rows(&worker_operation_id, &progress),
            );
        })
    })
    .await;
    app.state::<ActiveConversions>()
        .finish_preview(&operation_id);
    joined.map_err(internal_error)?
}

#[cfg(test)]
mod tests;
