use std::collections::HashSet;
use std::path::{Path, PathBuf};

use iqleb_core::InputFormat;
use iqleb_formats::Family;
use serde::Serialize;

use crate::error::{internal_error, AppError};
use crate::inputs::{
    bundle_dir_bytes, input_key, is_bundle_dir, is_skipped_in_folder, MAX_FANOUT_FILES,
};

pub(crate) const MAX_WALK_ENTRIES: usize = 100_000;
pub(crate) const MAX_WALK_DEPTH: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(tag = "kind"))]
pub(crate) enum FileSkip {
    Unsupported { name: String, reason: String },
    UnknownExtension,
    NoExtension,
    NotARegularFile,
    UnreadableFolder { message: String },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub(crate) struct PlannedFile {
    pub(crate) path: String,
    pub(crate) rel: String,
    pub(crate) bytes: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub(crate) format: Option<InputFormat>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub(crate) family: Option<Family>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub(crate) skip: Option<FileSkip>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub(crate) struct FolderPlan {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub(crate) root: Option<String>,
    pub(crate) files: Vec<PlannedFile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub(crate) truncated: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub(crate) enum PathKind {
    File,
    Folder,
}

fn shown(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn classify(path: &Path) -> (Option<InputFormat>, Option<FileSkip>) {
    if let Ok(format) = InputFormat::from_path(path) {
        return (Some(format), None);
    }
    let skip = match path.extension().and_then(|extension| extension.to_str()) {
        None => FileSkip::NoExtension,
        Some(extension) => iqleb_formats::known_unsupported(extension).map_or(
            FileSkip::UnknownExtension,
            |known| FileSkip::Unsupported {
                name: known.name.to_owned(),
                reason: known.reason.id().to_owned(),
            },
        ),
    };
    (None, Some(skip))
}

#[derive(Default)]
struct Walk {
    seen: HashSet<PathBuf>,
    files: Vec<PlannedFile>,
    visited: usize,
}

impl Walk {
    fn file(&mut self, path: PathBuf, rel: PathBuf) {
        if !self.seen.insert(input_key(&path)) {
            return;
        }
        let bundle = is_bundle_dir(&path);
        let metadata = if bundle {
            None
        } else {
            std::fs::metadata(&path).ok().filter(|meta| meta.is_file())
        };
        let (format, skip) = if bundle {
            classify(&path)
        } else {
            match metadata {
                Some(_) => classify(&path),
                None => (None, Some(FileSkip::NotARegularFile)),
            }
        };
        let bytes = if bundle {
            bundle_dir_bytes(&path).unwrap_or(0)
        } else {
            metadata.map_or(0, |meta| meta.len())
        };
        self.files.push(PlannedFile {
            path: shown(&path),
            rel: shown(&rel),
            bytes,
            format,
            family: format.map(InputFormat::family),
            skip,
        });
    }

    fn unreadable(&mut self, dir: &Path, rel: &Path, error: std::io::Error) {
        let rel = if rel.as_os_str().is_empty() {
            dir.file_name()
                .map_or_else(|| shown(dir), |name| shown(Path::new(name)))
        } else {
            shown(rel)
        };
        self.files.push(PlannedFile {
            path: shown(dir),
            rel,
            bytes: 0,
            format: None,
            family: None,
            skip: Some(FileSkip::UnreadableFolder {
                message: error.to_string(),
            }),
        });
    }

    fn folder(&mut self, dir: &Path, rel: &Path, depth: usize) {
        if depth > MAX_WALK_DEPTH || !self.seen.insert(input_key(dir)) {
            return;
        }
        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(error) => return self.unreadable(dir, rel, error),
        };
        for entry in entries {
            if self.visited >= MAX_WALK_ENTRIES {
                return;
            }
            self.visited += 1;
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => return self.unreadable(dir, rel, error),
            };
            let name = entry.file_name();
            if is_skipped_in_folder(&name) {
                continue;
            }
            let path = entry.path();
            let rel = rel.join(&name);
            match entry.file_type() {
                Ok(kind) if kind.is_dir() && is_bundle_dir(&path) => self.file(path, rel),
                Ok(kind) if kind.is_dir() => self.folder(&path, &rel, depth + 1),
                Ok(kind) if kind.is_symlink() && path.is_dir() => {}
                _ => self.file(path, rel),
            }
        }
    }
}

pub(crate) fn folder_plan(paths: &[String]) -> FolderPlan {
    let absolute = |raw: &String| std::path::absolute(raw).unwrap_or_else(|_| PathBuf::from(raw));
    let root = match paths {
        [only] if Path::new(only).is_dir() && !is_bundle_dir(Path::new(only)) => {
            Some(absolute(only))
        }
        _ => None,
    };
    let mut walk = Walk::default();
    for path in paths.iter().map(absolute) {
        let name = PathBuf::from(path.file_name().unwrap_or(path.as_os_str()));
        if path.is_dir() && !is_bundle_dir(&path) {
            let rel = if root.is_some() { PathBuf::new() } else { name };
            walk.folder(&path, &rel, 0);
        } else {
            walk.file(path, name);
        }
    }
    let mut files = walk.files;
    files.sort_by(|a, b| a.rel.cmp(&b.rel));
    let total = files.iter().filter(|file| file.format.is_some()).count();
    let mut kept = 0;
    files.retain(|file| {
        kept += usize::from(file.format.is_some());
        file.format.is_none() || kept <= MAX_FANOUT_FILES
    });
    FolderPlan {
        root: root.as_deref().map(shown),
        files,
        truncated: (total > MAX_FANOUT_FILES).then_some(total),
    }
}

pub(crate) fn path_kind(path: &Path) -> Option<PathKind> {
    let metadata = std::fs::metadata(path).ok()?;
    if metadata.is_dir() && !is_bundle_dir(path) {
        Some(PathKind::Folder)
    } else if metadata.is_dir() || metadata.is_file() {
        Some(PathKind::File)
    } else {
        None
    }
}

#[tauri::command]
pub(crate) async fn plan_folder(paths: Vec<String>) -> Result<FolderPlan, AppError> {
    tauri::async_runtime::spawn_blocking(move || folder_plan(&paths))
        .await
        .map_err(internal_error)
}

#[tauri::command]
pub(crate) async fn path_kinds(paths: Vec<String>) -> Result<Vec<Option<PathKind>>, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        paths
            .iter()
            .map(|path| path_kind(Path::new(path)))
            .collect()
    })
    .await
    .map_err(internal_error)
}

#[cfg(test)]
mod tests;
