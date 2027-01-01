use std::path::{Path, PathBuf};

use iqleb_core::{IqlebError, OutputFormat};

use super::saving::Replaceable;
use super::{
    ensure_descriptor_headroom, isolate_reservation_failure, non_unicode_name, unique_from,
    Folders, Reservation, MAX_FANOUT_FILES,
};
use crate::error::{fanout_truncated, AppError, AppErrorKind};

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub(crate) struct MirrorArgs {
    pub(crate) root: String,
}

#[derive(Debug, Default)]
pub(crate) struct CreatedDirs(Vec<PathBuf>);

impl Drop for CreatedDirs {
    fn drop(&mut self) {
        for dir in self.0.iter().rev() {
            let _ = std::fs::remove_dir(dir);
        }
    }
}

pub(crate) type Planned = (Vec<(PathBuf, Reservation)>, CreatedDirs);

fn io_error(path: &Path, source: std::io::Error) -> AppError {
    AppError::from(IqlebError::Io {
        path: path.display().to_string(),
        source,
    })
}

fn outside_source_folder(input: &Path, root: &Path) -> AppError {
    AppError::new(
        AppErrorKind::OutsideSourceFolder,
        format!(
            "'{}' is outside the folder '{}' whose subfolders are kept; convert it in its own run.",
            input.display(),
            root.display()
        ),
        [
            ("path", input.display().to_string()),
            ("folder", root.display().to_string()),
        ],
    )
}

fn outside_output_folder(dir: &Path, output_dir: &Path) -> AppError {
    AppError::new(
        AppErrorKind::OutsideOutputFolder,
        format!(
            "'{}' resolves outside the folder '{}' through a link; nothing was written for this file.",
            dir.display(),
            output_dir.display()
        ),
        [
            ("path", dir.display().to_string()),
            ("folder", output_dir.display().to_string()),
        ],
    )
}

fn inside_output_folder(input: &Path, output_dir: &Path) -> AppError {
    AppError::new(
        AppErrorKind::InsideOutputFolder,
        format!(
            "'{}' is already in the folder '{}' where the results are saved; it was left out.",
            input.display(),
            output_dir.display()
        ),
        [
            ("path", input.display().to_string()),
            ("folder", output_dir.display().to_string()),
        ],
    )
}

fn create_tracked(dir: &Path, existing: &Path, created: &mut CreatedDirs) -> std::io::Result<()> {
    let missing: Vec<&Path> = dir.ancestors().take_while(|a| *a != existing).collect();
    for path in missing.into_iter().rev() {
        std::fs::create_dir(path)?;
        created.0.push(path.to_path_buf());
    }
    Ok(())
}

struct Tree<'a> {
    root: &'a Path,
    resolved_root: PathBuf,
    output_dir: &'a Path,
    resolved_output: PathBuf,
}

impl Tree<'_> {
    fn holds_output(&self, resolved: &Path) -> bool {
        self.resolved_output != self.resolved_root && resolved.starts_with(&self.resolved_output)
    }

    fn mirrored_dir(&self, input: &Path, created: &mut CreatedDirs) -> Result<PathBuf, AppError> {
        if input.to_str().is_none() {
            return Err(non_unicode_name(input));
        }
        let resolved = std::fs::canonicalize(input).map_err(|e| io_error(input, e))?;
        let dir = iqleb_core::mirrored_output_dir(&resolved, &self.resolved_root, self.output_dir)
            .ok_or_else(|| outside_source_folder(input, self.root))?;
        let existing = dir
            .ancestors()
            .find(|ancestor| ancestor.symlink_metadata().is_ok())
            .unwrap_or(Path::new("."));
        let resolved_existing =
            std::fs::canonicalize(existing).map_err(|e| io_error(existing, e))?;
        if !resolved_existing.starts_with(&self.resolved_output) {
            return Err(outside_output_folder(&dir, self.output_dir));
        }
        create_tracked(&dir, existing, created).map_err(|e| io_error(&dir, e))?;
        Ok(dir)
    }
}

pub(super) fn plan_mirrored(
    items: Vec<(PathBuf, Result<OutputFormat, AppError>)>,
    root: &Path,
    output_dir: &Path,
    replaceable: &Replaceable,
) -> Result<Planned, AppError> {
    let tree = Tree {
        root,
        resolved_root: std::fs::canonicalize(root).map_err(|e| io_error(root, e))?,
        output_dir,
        resolved_output: std::fs::canonicalize(output_dir).map_err(|e| io_error(output_dir, e))?,
    };
    let held: Vec<bool> = items
        .iter()
        .map(|(input, _)| {
            std::fs::canonicalize(input).is_ok_and(|resolved| tree.holds_output(&resolved))
        })
        .collect();
    let converted = held.iter().filter(|held| !**held).count();
    if converted > MAX_FANOUT_FILES {
        return Err(fanout_truncated(root, converted, MAX_FANOUT_FILES));
    }
    if let Some((first, _)) = items.first() {
        ensure_descriptor_headroom(first)?;
    }
    let mut created = CreatedDirs::default();
    let mut swept = Folders::new();
    let planned = items
        .into_iter()
        .zip(held)
        .map(|((input, to), held)| {
            if held {
                let left_out = Err(inside_output_folder(&input, output_dir));
                return Ok((input, left_out));
            }
            let output = match to.and_then(|to| Ok((to, tree.mirrored_dir(&input, &mut created)?)))
            {
                Ok((to, dir)) => {
                    let name = iqleb_core::default_output_path(&input, to);
                    let base = dir.join(name.file_name().unwrap_or_default());
                    isolate_reservation_failure(unique_from(base, to, &mut swept, replaceable))?
                }
                Err(error) => Err(error),
            };
            Ok((input, output))
        })
        .collect::<Result<_, AppError>>()?;
    Ok((planned, created))
}

#[cfg(test)]
mod tests;
