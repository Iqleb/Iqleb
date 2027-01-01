use std::path::Path;

use iqleb_core::{Detail, IqlebError, Ours};

use crate::batch::ASSUMED_MERGES_CASE;

const NAME_MAX: usize = 255;
#[cfg(unix)]
const NAME_TOO_LONG: i32 = if cfg!(any(target_os = "linux", target_os = "android")) {
    36
} else {
    63
};
#[cfg(windows)]
const NAME_TOO_LONG: i32 = 123;
#[cfg(unix)]
const PERMISSION_DENIED: i32 = 13;
#[cfg(windows)]
const PATH_NOT_FOUND: i32 = 3;

pub(super) fn merges_case_without_writing(directory: &Path) -> bool {
    std::fs::read_dir(directory)
        .into_iter()
        .flatten()
        .flatten()
        .find_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let lower = name.to_lowercase();
            let other = if lower == name {
                name.to_uppercase()
            } else {
                lower
            };
            (other != name).then_some((name, other))
        })
        .map_or(ASSUMED_MERGES_CASE, |(name, other)| {
            match (
                std::fs::canonicalize(directory.join(name)),
                std::fs::canonicalize(directory.join(other)),
            ) {
                (Ok(first), Ok(second)) => first == second,
                _ => false,
            }
        })
}

#[cfg(unix)]
fn name_length(name: &std::ffi::OsStr) -> usize {
    use std::os::unix::ffi::OsStrExt;
    name.as_bytes().len()
}

#[cfg(windows)]
fn name_length(name: &std::ffi::OsStr) -> usize {
    use std::os::windows::ffi::OsStrExt;
    name.encode_wide().count()
}

fn name_rejected(folder: &Path, name: &std::ffi::OsStr) -> bool {
    if cfg!(target_os = "macos") {
        let existing = folder
            .ancestors()
            .find(|ancestor| ancestor.is_dir())
            .unwrap_or_else(|| Path::new("."));
        return std::fs::symlink_metadata(existing.join(name))
            .is_err_and(|error| error.kind() == std::io::ErrorKind::InvalidFilename);
    }
    name_length(name) > NAME_MAX
}

#[cfg(unix)]
pub(super) fn unusable_folder(folder: &Path) -> Option<std::io::Error> {
    std::fs::metadata(folder.join(".")).err()
}

#[cfg(windows)]
pub(super) fn unusable_folder(folder: &Path) -> Option<std::io::Error> {
    match std::fs::metadata(folder) {
        Ok(metadata) if metadata.is_dir() => None,
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Some(error),
        _ => Some(std::io::Error::from_raw_os_error(PATH_NOT_FOUND)),
    }
}

#[cfg(unix)]
fn read_only_folder(output: &Path) -> Option<IqlebError> {
    let folder = output
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    std::fs::metadata(folder)
        .is_ok_and(|metadata| metadata.is_dir() && metadata.permissions().readonly())
        .then(|| IqlebError::WriteFailed {
            path: folder.display().to_string(),
            detail: Detail::Ours(Box::new(Ours::OutputDirectoryReservationFailed {
                message: std::io::Error::from_raw_os_error(PERMISSION_DENIED).to_string(),
            })),
        })
}

#[cfg(windows)]
fn read_only_folder(_output: &Path) -> Option<IqlebError> {
    None
}

pub(super) fn unwritable_destination(output: &Path) -> Option<IqlebError> {
    read_only_folder(output).or_else(|| {
        output
            .file_name()
            .is_some_and(|name| {
                name_rejected(output.parent().unwrap_or_else(|| Path::new(".")), name)
            })
            .then(|| IqlebError::WriteFailed {
                path: output.display().to_string(),
                detail: Detail::Ours(Box::new(Ours::OutputNameRejected {
                    message: std::io::Error::from_raw_os_error(NAME_TOO_LONG).to_string(),
                })),
            })
    })
}

pub(super) fn oversized_output_dir(directory: &Path) -> Option<String> {
    directory
        .ancestors()
        .take_while(|ancestor| !ancestor.is_dir())
        .filter_map(Path::file_name)
        .any(|name| name_rejected(directory, name))
        .then(|| {
            format!(
                "creating {}: {}",
                directory.display(),
                std::io::Error::from_raw_os_error(NAME_TOO_LONG)
            )
        })
}
