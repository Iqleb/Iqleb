#[cfg(target_os = "linux")]
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
#[cfg(target_os = "linux")]
use std::process::{Child, Command, Stdio};
#[cfg(target_os = "linux")]
use std::time::{Duration, Instant};

use tauri::Manager;
use tauri_plugin_opener::OpenerExt;

#[cfg(windows)]
use crate::error::internal_error;
#[cfg(any(not(target_os = "linux"), test))]
use crate::error::system_error;
use crate::error::{AppError, AppErrorKind};
#[cfg(windows)]
use crate::keyboard;
use crate::known_inputs::{InputLookup, KnownInputs};
use crate::known_outputs::{KnownOutputs, OutputLookup};

fn gate(outputs: &KnownOutputs, path: &str) -> Result<PathBuf, AppError> {
    let candidate = PathBuf::from(path);
    match outputs.lookup(path) {
        OutputLookup::Known => Ok(candidate),
        OutputLookup::Missing => Err(missing_output(&candidate)),
        OutputLookup::Unknown => Err(AppError::new(
            AppErrorKind::Forbidden,
            "that path wasn't produced by this session",
            [],
        )),
    }
}

fn missing_output(path: &Path) -> AppError {
    let file = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let folder = path
        .parent()
        .map(|parent| parent.display().to_string())
        .unwrap_or_default();
    AppError::new(
        AppErrorKind::OutputMissing,
        format!("{file} is no longer in {folder}. It may have been moved, renamed or deleted."),
        [("file", file), ("folder", folder)],
    )
}

fn known_output(app: &tauri::AppHandle, path: &str) -> Result<PathBuf, AppError> {
    gate(&app.state::<KnownOutputs>(), path)
}

fn source_gate(inputs: &KnownInputs, path: &str) -> Result<PathBuf, AppError> {
    let candidate = PathBuf::from(path);
    match inputs.lookup(path) {
        InputLookup::Known => Ok(candidate),
        InputLookup::Missing => Err(as_source(missing_output(&candidate))),
        InputLookup::Unknown => Err(AppError::new(
            AppErrorKind::Forbidden,
            "that path wasn't opened by this session, or Iqleb doesn't read its file type",
            [],
        )),
    }
}

fn as_source(error: AppError) -> AppError {
    if error.kind != AppErrorKind::OutputMissing.as_str() {
        return error;
    }
    AppError {
        kind: AppErrorKind::SourceMissing.as_str().to_string(),
        ..error
    }
}

fn with_source(
    inputs: &KnownInputs,
    path: &str,
    act: impl FnOnce(PathBuf) -> Result<(), AppError>,
) -> Result<(), AppError> {
    source_gate(inputs, path).and_then(act).map_err(as_source)
}

#[tauri::command]
pub(crate) fn open_source_path(app: tauri::AppHandle, path: String) -> Result<(), AppError> {
    with_source(&app.state::<KnownInputs>(), &path, |candidate| {
        open(&app, candidate)
    })
}

#[tauri::command]
pub(crate) fn reveal_source_path(app: tauri::AppHandle, path: String) -> Result<(), AppError> {
    with_source(&app.state::<KnownInputs>(), &path, |candidate| {
        reveal(&app, candidate)
    })
}

const CHOOSER_OFFERED: bool = cfg!(windows);

fn no_chooser() -> AppError {
    AppError::new(
        AppErrorKind::Forbidden,
        "this system has no app chooser",
        [],
    )
}

fn choosable(
    offered: bool,
    outputs: &KnownOutputs,
    inputs: &KnownInputs,
    path: &str,
) -> Result<PathBuf, AppError> {
    if !offered {
        return Err(no_chooser());
    }
    match gate(outputs, path) {
        Err(error) if error.kind == AppErrorKind::Forbidden.as_str() => source_gate(inputs, path),
        known => known,
    }
}

#[tauri::command]
pub(crate) async fn choose_app_for_path(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    path: String,
) -> Result<(), AppError> {
    let candidate = choosable(
        CHOOSER_OFFERED,
        &app.state::<KnownOutputs>(),
        &app.state::<KnownInputs>(),
        &path,
    )?;
    show_chooser(&window, candidate).await
}

#[cfg(windows)]
async fn show_chooser(window: &tauri::WebviewWindow, candidate: PathBuf) -> Result<(), AppError> {
    let owner = window.hwnd().map_err(internal_error)?.0 as isize;
    let (shown, mut closed) = tauri::async_runtime::channel(1);
    window
        .run_on_main_thread(move || {
            let _ = shown.try_send(choose_app::show(owner, &candidate));
        })
        .map_err(internal_error)?;
    let ended = closed.recv().await;
    keyboard::return_after_dialog(window.clone());
    ended.unwrap_or_else(|| Err(internal_error("the app chooser did not run")))
}

#[cfg(not(windows))]
async fn show_chooser(_window: &tauri::WebviewWindow, _candidate: PathBuf) -> Result<(), AppError> {
    Err(no_chooser())
}

#[tauri::command]
pub(crate) fn open_output_path(app: tauri::AppHandle, path: String) -> Result<(), AppError> {
    let candidate = known_output(&app, &path)?;
    open(&app, candidate)
}

#[cfg(not(target_os = "linux"))]
fn open(app: &tauri::AppHandle, candidate: PathBuf) -> Result<(), AppError> {
    app.opener()
        .open_path(candidate.display().to_string(), None::<&str>)
        .map_err(|reason| opener_refused(cfg!(target_os = "macos"), &candidate, reason))
}

#[cfg(any(not(target_os = "linux"), test))]
fn opener_refused(macos: bool, candidate: &Path, reason: impl ToString) -> AppError {
    if macos && candidate.exists() {
        no_application()
    } else {
        system_error(AppErrorKind::OpenFailed, candidate, reason)
    }
}

#[cfg(target_os = "linux")]
fn open(_app: &tauri::AppHandle, candidate: PathBuf) -> Result<(), AppError> {
    open_with_default_application(&candidate, OsStr::new("xdg-open"))
}

#[tauri::command]
pub(crate) fn reveal_output_path(app: tauri::AppHandle, path: String) -> Result<(), AppError> {
    let candidate = known_output(&app, &path)?;
    reveal(&app, candidate)
}

#[cfg(not(target_os = "linux"))]
fn reveal(app: &tauri::AppHandle, candidate: PathBuf) -> Result<(), AppError> {
    app.opener()
        .reveal_item_in_dir(&candidate)
        .map_err(|reason| system_error(AppErrorKind::RevealFailed, &candidate, reason))
}

#[cfg(target_os = "linux")]
const OPENER_WAIT: Duration = Duration::from_millis(1500);

#[cfg(target_os = "linux")]
const OPENER_POLL: Duration = Duration::from_millis(20);

#[cfg(target_os = "linux")]
fn reveal(app: &tauri::AppHandle, candidate: PathBuf) -> Result<(), AppError> {
    reveal_or_open_folder(
        &candidate,
        |path| app.opener().reveal_item_in_dir(path).is_ok(),
        OsStr::new("xdg-open"),
    )
}

#[cfg(target_os = "linux")]
fn reveal_or_open_folder(
    candidate: &Path,
    reveal: impl FnOnce(&Path) -> bool,
    opener: &OsStr,
) -> Result<(), AppError> {
    if reveal(candidate) {
        return Ok(());
    }
    let folder = candidate
        .parent()
        .and_then(|parent| std::fs::canonicalize(parent).ok())
        .ok_or_else(no_file_manager)?;
    run_opener(opener, &folder, no_file_manager)
}

#[cfg(target_os = "linux")]
pub(super) fn run_opener(
    opener: &OsStr,
    target: &Path,
    failure: fn() -> AppError,
) -> Result<(), AppError> {
    run_opener_with(opener, target, failure, start_reaper)
}

#[cfg(target_os = "linux")]
fn start_reaper(mut child: Child) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("opener-reaper".into())
        .spawn(move || child.wait())
        .map(drop)
}

#[cfg(target_os = "linux")]
fn run_opener_with(
    opener: &OsStr,
    target: &Path,
    failure: fn() -> AppError,
    reaper: impl FnOnce(Child) -> std::io::Result<()>,
) -> Result<(), AppError> {
    let mut child = Command::new(opener)
        .arg(target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| failure())?;
    let deadline = Instant::now() + OPENER_WAIT;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(_)) | Err(_) => return Err(failure()),
            Ok(None) if Instant::now() >= deadline => {
                let _ = reaper(child);
                return Ok(());
            }
            Ok(None) => std::thread::sleep(OPENER_POLL),
        }
    }
}

#[cfg(target_os = "linux")]
fn open_with_default_application(candidate: &Path, opener: &OsStr) -> Result<(), AppError> {
    let target = std::fs::canonicalize(candidate).map_err(|_| missing_output(candidate))?;
    run_opener(opener, &target, no_application)
}

fn no_application() -> AppError {
    AppError::new(
        AppErrorKind::NoApplication,
        "No application is set to open this file.",
        [],
    )
}

#[cfg(target_os = "linux")]
fn no_file_manager() -> AppError {
    AppError::new(
        AppErrorKind::NoFileManager,
        "No file manager could be reached to show the folder.",
        [],
    )
}

#[cfg(windows)]
mod choose_app;

#[cfg(test)]
mod choose_tests;

#[cfg(all(test, target_os = "linux"))]
mod spawn_tests;

#[cfg(test)]
mod tests;
