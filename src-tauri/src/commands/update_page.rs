#[cfg(target_os = "linux")]
use std::ffi::OsStr;
#[cfg(target_os = "linux")]
use std::path::Path;

#[cfg(not(target_os = "linux"))]
use tauri_plugin_opener::OpenerExt;

use super::app_info::{arch_name, InstallKind};
use crate::error::{AppError, AppErrorKind};

const UPDATE_PAGE: &str = "https://iqleb.github.io/Iqleb/update";

pub(crate) fn update_page_url(os: &str, arch: &'static str, version: &str) -> Option<String> {
    let arch = arch_name(arch);
    (matches!(os, "windows" | "linux" | "macos") && matches!(arch, "x64" | "arm64"))
        .then(|| format!("{UPDATE_PAGE}#v={version}&os={os}-{arch}"))
}

pub(crate) fn update_page_url_for_install(
    install_kind: InstallKind,
    os: &str,
    arch: &'static str,
    version: &str,
) -> Option<String> {
    if install_kind == InstallKind::MicrosoftStore {
        return None;
    }
    update_page_url(os, arch, version)
}

pub(crate) fn own_update_page_url() -> Option<String> {
    update_page_url_for_install(
        super::app_info::current_install_kind(),
        std::env::consts::OS,
        std::env::consts::ARCH,
        env!("CARGO_PKG_VERSION"),
    )
}

fn is_extension(value: &str) -> bool {
    value.len() <= 16
        && value.bytes().any(|byte| byte.is_ascii_lowercase())
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
}

fn with_extension(url: String, extension: Option<&str>) -> Option<String> {
    match extension {
        None => Some(url),
        Some(extension) => is_extension(extension).then(|| format!("{url}&ext={extension}")),
    }
}

fn no_browser() -> AppError {
    AppError::new(
        AppErrorKind::NoApplication,
        "No web browser could be opened.",
        [],
    )
}

#[tauri::command]
pub(crate) fn open_update_page(
    app: tauri::AppHandle,
    extension: Option<String>,
) -> Result<(), AppError> {
    let url = own_update_page_url()
        .and_then(|url| with_extension(url, extension.as_deref()))
        .ok_or_else(no_browser)?;
    open_url(&app, &url)
}

#[cfg(not(target_os = "linux"))]
fn open_url(app: &tauri::AppHandle, url: &str) -> Result<(), AppError> {
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|_| no_browser())
}

#[cfg(target_os = "linux")]
fn open_url(_app: &tauri::AppHandle, url: &str) -> Result<(), AppError> {
    open_url_with(OsStr::new("xdg-open"), url)
}

#[cfg(target_os = "linux")]
fn open_url_with(opener: &OsStr, url: &str) -> Result<(), AppError> {
    super::open::run_opener(opener, Path::new(url), no_browser)
}

#[cfg(test)]
mod tests;
