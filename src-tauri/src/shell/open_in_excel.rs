use std::ffi::OsString;
use std::os::windows::ffi::OsStrExt;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use iqleb_core::{ConversionCancellation, NoteKind, OutputFormat};

use super::{shell_open, SystemNotifier};
use crate::commands::convert::ConvertOutcome;
use crate::commands::LaunchResult;
use crate::error::{internal_error, system_error, AppError, AppErrorKind};
use crate::inputs::{ensure_regular_input, saving::Saving};
use crate::shell_common::{shell_convert_options, Notifier};
use crate::shell_strings as strings;

const EXCEL_PATH_UNITS: usize = 218;

static RESULT_TO_SHOW: Mutex<Option<LaunchResult>> = Mutex::new(None);

pub(crate) fn take_result_to_show() -> Option<LaunchResult> {
    RESULT_TO_SHOW
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
}

fn workbook(input: &Path) -> Result<ConvertOutcome, AppError> {
    ensure_regular_input(input)?;
    let output = Saving::default().single(input, OutputFormat::Xlsx)?;
    let published = catch_unwind(AssertUnwindSafe(|| {
        crate::publish::convert_proved(
            input,
            &output,
            &shell_convert_options(OutputFormat::Xlsx),
            &ConversionCancellation::new(),
            |_| {},
            || {},
        )
    }))
    .unwrap_or_else(|_| Err(internal_error(strings::INTERNAL_ERROR)))?;
    Ok(ConvertOutcome::published(published, &output))
}

fn leaves_data_out(outcome: &ConvertOutcome) -> bool {
    outcome
        .note_details
        .iter()
        .any(|detail| detail.kind.is_loss() || detail.kind == NoteKind::JsonMembersLeftOut)
}

fn opened(output: &Path, open: impl FnOnce(&Path) -> Result<(), String>) -> Result<(), AppError> {
    if output.as_os_str().encode_wide().count() > EXCEL_PATH_UNITS {
        return Err(AppError::new(
            AppErrorKind::WorkbookPathTooLong,
            strings::WORKBOOK_PATH_TOO_LONG,
            [
                ("path", output.display().to_string()),
                ("limit", EXCEL_PATH_UNITS.to_string()),
            ],
        ));
    }
    open(output).map_err(|reason| system_error(AppErrorKind::OpenFailed, output, reason))
}

fn result_to_show(
    input: &Path,
    open: impl FnOnce(&Path) -> Result<(), String>,
) -> Option<LaunchResult> {
    let (outcome, error) = match workbook(input) {
        Ok(outcome) => {
            if leaves_data_out(&outcome) {
                (Some(outcome), None)
            } else {
                let error = opened(Path::new(&outcome.output_path), open).err()?;
                (Some(outcome), Some(error))
            }
        }
        Err(error) => (None, Some(error)),
    };
    Some(LaunchResult {
        input: input.display().to_string(),
        outcome,
        error,
    })
}

fn alert(result: &LaunchResult, notifier: &impl Notifier) {
    let title = if result.outcome.is_some() {
        strings::APP_NAME
    } else {
        strings::FAILURE_TITLE
    };
    let saved = result.outcome.iter().flat_map(|outcome| {
        std::iter::once(strings::converted_to(&outcome.output_path)).chain(outcome.notes.clone())
    });
    let lines: Vec<String> = saved
        .chain(result.error.iter().map(|error| error.message.clone()))
        .collect();
    notifier.alert(title, &lines.join("\n"));
}

pub(crate) fn open_in_excel(args: &[OsString]) -> Option<i32> {
    let [input] = args else {
        SystemNotifier.alert(strings::FAILURE_TITLE, strings::ONE_FILE_FOR_EXCEL);
        return Some(1);
    };
    let input = std::path::absolute(input).unwrap_or_else(|_| input.into());
    let Some(result) = result_to_show(&input, shell_open::open_and_wait) else {
        return Some(0);
    };
    if tauri::webview_version().is_err() {
        alert(&result, &SystemNotifier);
        return Some(1);
    }
    *RESULT_TO_SHOW
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some(result);
    None
}

#[cfg(test)]
mod tests;
