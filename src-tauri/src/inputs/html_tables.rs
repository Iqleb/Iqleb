use std::io;
use std::path::{Path, PathBuf};

use iqleb_core::{InputFormat, IqlebError, OutputFormat};

use crate::error::{internal_error, AppError};

const NAME: &str = "page.html-tables";

#[derive(Debug)]
pub(crate) struct Reading {
    path: PathBuf,
    shown: Option<PathBuf>,
    _dir: Option<tempfile::TempDir>,
}

impl Reading {
    pub(crate) fn tables(input: &Path) -> Result<Self, AppError> {
        if InputFormat::from_path(input).map_err(IqlebError::from)? != InputFormat::Html {
            return Err(internal_error("only an HTML page is read for its tables"));
        }
        crate::inputs::ensure_single_input(input)?;
        let mut dir = tempfile::Builder::new();
        dir.prefix("iqleb-tables-");
        #[cfg(unix)]
        dir.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700));
        let dir = dir.tempdir().map_err(internal_error)?;
        let path = dir.path().join(NAME);
        link_or_copy(input, &path).map_err(|source| {
            AppError::from(IqlebError::Io {
                path: input.display().to_string(),
                source,
            })
        })?;
        Ok(Reading {
            path,
            shown: Some(input.to_path_buf()),
            _dir: Some(dir),
        })
    }

    pub(crate) fn for_target(input: &Path, to: OutputFormat) -> Result<Self, AppError> {
        let gives = |format| iqleb_formats::allowed_outputs(format).contains(&to);
        if InputFormat::from_path(input).is_ok_and(|format| format == InputFormat::Html)
            && gives(InputFormat::HtmlTables)
            && !gives(InputFormat::Html)
        {
            return Self::tables(input);
        }
        Ok(Reading {
            path: input.to_path_buf(),
            shown: None,
            _dir: None,
        })
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn naming_input(&self, mut error: AppError) -> AppError {
        if let Some(shown) = &self.shown {
            let (alias, shown) = (self.path.display().to_string(), shown.display().to_string());
            error.message = error.message.replace(&alias, &shown);
            for value in error.fields.values_mut() {
                *value = value.replace(&alias, &shown);
            }
        }
        error
    }
}

fn link_or_copy(input: &Path, alias: &Path) -> io::Result<()> {
    let absolute = std::fs::canonicalize(input)?;
    if std::fs::hard_link(&absolute, alias).is_ok() {
        return Ok(());
    }
    #[cfg(unix)]
    if std::os::unix::fs::symlink(&absolute, alias).is_ok() {
        return Ok(());
    }
    std::fs::copy(&absolute, alias).map(drop)
}

#[cfg(test)]
mod tests;
