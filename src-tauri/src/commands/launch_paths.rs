use std::ffi::OsString;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use iqleb_shell_ext::identity::{CONVERT_SILENT_VERB, OPEN_IN_EXCEL_VERB};

const SHELL_VERBS: [&str; 6] = [
    "register-context-menu",
    "unregister-context-menu",
    "add-to-path",
    "remove-from-path",
    CONVERT_SILENT_VERB,
    OPEN_IN_EXCEL_VERB,
];

#[derive(Default)]
pub(crate) struct LaunchPaths(Mutex<Vec<String>>);

impl LaunchPaths {
    pub(crate) fn from_args(args: impl IntoIterator<Item = OsString>) -> Self {
        Self(Mutex::new(launch_paths(args)))
    }

    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn add(&self, paths: Vec<String>) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(paths);
    }

    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

pub(crate) fn launch_paths(args: impl IntoIterator<Item = OsString>) -> Vec<String> {
    let args: Vec<String> = args
        .into_iter()
        .filter_map(|arg| arg.into_string().ok())
        .collect();
    if args
        .first()
        .is_some_and(|verb| SHELL_VERBS.contains(&verb.as_str()))
    {
        return Vec::new();
    }
    args.iter()
        .filter(|arg| !arg.starts_with('-') && Path::new(arg).exists())
        .filter_map(|arg| {
            std::path::absolute(arg)
                .ok()?
                .into_os_string()
                .into_string()
                .ok()
        })
        .collect()
}

#[cfg(any(target_os = "macos", test))]
pub(crate) fn opened_paths(urls: &[tauri::Url]) -> Vec<String> {
    let files = urls.iter().filter_map(|url| url.to_file_path().ok());
    launch_paths(files.map(|path| {
        path.components()
            .collect::<std::path::PathBuf>()
            .into_os_string()
    }))
}

#[tauri::command]
pub(crate) fn take_launch_paths(paths: tauri::State<'_, LaunchPaths>) -> Vec<String> {
    paths.take()
}

#[cfg(test)]
mod tests;
