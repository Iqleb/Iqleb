use std::sync::{Mutex, PoisonError};

use serde::Serialize;

use crate::commands::convert::ConvertOutcome;
use crate::error::AppError;
use crate::known_outputs::KnownOutputs;
use crate::publish::record_kept;

#[derive(Debug, Serialize)]
#[cfg_attr(not(windows), allow(dead_code))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(rename_all = "camelCase"))]
pub(crate) struct LaunchResult {
    pub(crate) input: String,
    pub(crate) outcome: Option<ConvertOutcome>,
    pub(crate) error: Option<AppError>,
}

#[derive(Default)]
pub(crate) struct LaunchedResult(Mutex<Option<LaunchResult>>);

impl LaunchedResult {
    pub(crate) fn new(result: Option<LaunchResult>) -> Self {
        Self(Mutex::new(result))
    }

    pub(crate) fn take(&self, known: &KnownOutputs) -> Option<LaunchResult> {
        let result = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()?;
        if let Some(outcome) = &result.outcome {
            known.record((&outcome.output_path).into());
        }
        if let Some(error) = &result.error {
            record_kept(known, error);
        }
        Some(result)
    }
}

#[tauri::command]
pub(crate) fn take_launch_result(
    result: tauri::State<'_, LaunchedResult>,
    known: tauri::State<'_, KnownOutputs>,
) -> Option<LaunchResult> {
    result.take(&known)
}

#[cfg(test)]
mod tests;
