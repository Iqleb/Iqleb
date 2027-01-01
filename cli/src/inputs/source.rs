use std::path::Path;

use iqleb_core::{InputFormat, UnsupportedInput};

use crate::batch::PlanError;

pub(crate) fn is_bundle_dir(path: &Path) -> bool {
    path.is_dir() && InputFormat::from_path(path).is_ok_and(InputFormat::is_bundle_directory)
}

pub(crate) fn check_regular_input(path: &Path) -> Result<(), String> {
    let Ok(metadata) = std::fs::metadata(path) else {
        return Ok(());
    };
    let kind = metadata.file_type();
    if kind.is_file() || (kind.is_dir() && is_bundle_dir(path)) {
        return Ok(());
    }
    if kind.is_dir() {
        return Err(format!(
            "'{}' is a directory; pass one of its files.",
            path.display()
        ));
    }
    Err(format!(
        "'{}' is {}, not a regular file; pipe it in with '-' instead.",
        path.display(),
        special_kind(kind)
    ))
}

#[cfg(unix)]
fn special_kind(kind: std::fs::FileType) -> &'static str {
    use std::os::unix::fs::FileTypeExt;
    if kind.is_fifo() {
        "a FIFO"
    } else if kind.is_socket() {
        "a socket"
    } else if kind.is_char_device() {
        "a character device"
    } else if kind.is_block_device() {
        "a block device"
    } else {
        "a special file"
    }
}

#[cfg(not(unix))]
fn special_kind(_: std::fs::FileType) -> &'static str {
    "a special file"
}

pub(crate) fn input_format(path: &Path) -> Result<InputFormat, PlanError> {
    check_regular_input(path)?;
    InputFormat::from_path(path).map_err(|error| {
        if let Some(missing) = missing_input(path) {
            return PlanError::Core(missing);
        }
        match error {
            UnsupportedInput::Format(error) => PlanError::Message(error.to_string()),
            UnsupportedInput::Addon(error) => PlanError::Core(error.into()),
            UnsupportedInput::Compression(error) => PlanError::Core(error.into()),
        }
    })
}

pub(crate) fn missing_input(path: &Path) -> Option<iqleb_core::IqlebError> {
    std::fs::metadata(path)
        .err()
        .map(|source| iqleb_core::IqlebError::Io {
            path: path.display().to_string(),
            source,
        })
}
