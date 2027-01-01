use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use iqleb_core::{Detail, InputFormat, IqlebError};

static SCHEMA_FILE: OnceLock<PathBuf> = OnceLock::new();

pub(crate) fn protect_schema_file(path: PathBuf) {
    let _ = SCHEMA_FILE.set(path);
}

pub(crate) fn check_output_is_not_schema_file(output: &Path) -> Result<(), IqlebError> {
    let replaced = SCHEMA_FILE.get().is_some_and(|schema| {
        iqleb_core::check_output_is_not_input(schema, output, InputFormat::Csv).is_err()
            || is_same_file(schema, output)
    });
    if !replaced {
        return Ok(());
    }
    Err(IqlebError::WriteFailed {
        path: output.display().to_string(),
        detail: Detail::Foreign(
            "it is the file given to --schema-file, and the conversion would replace it. Choose another output name or folder."
                .to_string(),
        ),
    })
}

#[cfg(windows)]
pub(super) fn is_same_file(first: &Path, second: &Path) -> bool {
    let (Ok(from), Ok(to)) = (first.canonicalize(), second.canonicalize()) else {
        return false;
    };
    from.components().next() != to.components().next()
        && from.file_name() == to.file_name()
        && same_file::is_same_file(first, second).unwrap_or(false)
}

#[cfg(not(windows))]
pub(super) fn is_same_file(_: &Path, _: &Path) -> bool {
    false
}
