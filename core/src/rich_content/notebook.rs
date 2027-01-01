mod ansi;
mod build;
mod omission;
mod outputs;
mod scan;
mod tree;

use std::cell::Cell;
use std::io::Read;
use std::path::Path;

use serde_json::Value;
use thiserror::Error;

use crate::detail::Ours;
use crate::document_security::{SafetyCode, SafetyError, WorkControl, MIB};

use self::build::Builder;
use super::{Document, DocumentSection};

pub(super) const PART: &str = "Jupyter notebook";
pub(super) const MAX_INPUT_BYTES: u64 = 64 * MIB;
pub(super) const MAX_NESTING: usize = 64;
pub(super) const MAX_VALUES: u64 = 2_000_000;
pub(super) const MAX_CELLS: usize = 10_000;
pub(super) const MAX_OUTPUTS: usize = 100_000;
pub(super) const MAX_TEXT_BYTES: u64 = 16 * MIB;
pub(super) const MAX_DIAGNOSTICS: usize = 256;
pub(super) const MAX_IMAGES: usize = 500;
pub(super) const MAX_LANGUAGE_CHARS: usize = 32;
const SUPPORTED_NBFORMAT: u64 = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotebookImportReport {
    pub document: Document,
    pub version: String,
}

#[derive(Debug, Error)]
pub enum NotebookReadError {
    #[error("Could not read '{path}': {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("'{path}' cannot be imported as a Jupyter notebook ({code} at {stage}): {message}")]
    Refused {
        path: String,
        code: &'static str,
        stage: &'static str,
        message: String,
    },
}

impl NotebookReadError {
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Io { .. } => "io",
            Self::Refused { code, .. } => code,
        }
    }
}

fn refused(path: &str, error: SafetyError) -> NotebookReadError {
    NotebookReadError::Refused {
        path: path.to_owned(),
        code: error.code().as_str(),
        stage: error.stage(),
        message: match error.target_value() {
            Some(target) => format!("{target}: {}", error.detail()),
            None => error.detail().to_owned(),
        },
    }
}

pub fn read_notebook(input: &Path) -> Result<NotebookImportReport, NotebookReadError> {
    read_notebook_with_control(input, &WorkControl::default())
}

pub(crate) fn read_notebook_with_control(
    input: &Path,
    control: &WorkControl,
) -> Result<NotebookImportReport, NotebookReadError> {
    let path = input.display().to_string();
    let io_error = |source| NotebookReadError::Io {
        path: path.clone(),
        source,
    };
    let file = std::fs::File::open(input).map_err(io_error)?;
    let length = file.metadata().map_err(io_error)?.len();
    if length > MAX_INPUT_BYTES {
        return Err(refused(
            &path,
            SafetyError::limit("notebook-input", "notebook bytes", length, MAX_INPUT_BYTES),
        ));
    }
    let mut bytes = Vec::new();
    file.take(MAX_INPUT_BYTES)
        .read_to_end(&mut bytes)
        .map_err(io_error)?;
    read_notebook_bytes(&bytes, control).map_err(|error| refused(&path, error))
}

fn read_notebook_bytes(
    bytes: &[u8],
    control: &WorkControl,
) -> Result<NotebookImportReport, SafetyError> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    scan::check(bytes, control)?;
    let duplicate = Cell::new(None);
    let root = tree::parse(bytes, &duplicate).map_err(|error| {
        let (line, col) = (error.line().max(1), error.column().max(1));
        let detail = match duplicate.take() {
            Some(key) => format!("duplicate key '{key}' in an object at line {line}, col {col}"),
            None => format!(
                "the file is not valid JSON: {}",
                Ours::JsonDamaged { line, col }
            ),
        };
        SafetyError::new(SafetyCode::Malformed, "notebook-json", detail)
    })?;
    let version = version(&root)?;
    let notebook = Builder::run(&root, control)?;
    if notebook.blocks.is_empty() {
        return Err(SafetyError::target(
            SafetyCode::UnsupportedContent,
            "notebook-content",
            PART,
            "the notebook has no readable text or images in its cells",
        ));
    }
    let document = Document {
        media: notebook.media,
        sections: vec![DocumentSection {
            blocks: notebook.blocks,
            ..DocumentSection::default()
        }],
        diagnostics: notebook.diagnostics,
        ..Document::default()
    };
    document.validate().map_err(|error| {
        SafetyError::new(
            SafetyCode::Malformed,
            "notebook-model",
            format!("the converted notebook does not form a valid document: {error:?}"),
        )
    })?;
    Ok(NotebookImportReport { document, version })
}

fn version(root: &Value) -> Result<String, SafetyError> {
    let Some(object) = root.as_object() else {
        return Err(SafetyError::new(
            SafetyCode::Malformed,
            "notebook-format",
            "the JSON file is not a notebook object",
        ));
    };
    match object.get("nbformat").and_then(Value::as_u64) {
        Some(SUPPORTED_NBFORMAT) => {
            let minor = object
                .get("nbformat_minor")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            Ok(format!("{SUPPORTED_NBFORMAT}.{minor}"))
        }
        Some(other) => Err(SafetyError::new(
            SafetyCode::UnsupportedFeature,
            "notebook-format",
            format!("nbformat {other} is not supported; only nbformat 4 notebooks are read"),
        )),
        None => Err(SafetyError::new(
            SafetyCode::Malformed,
            "notebook-format",
            "the JSON file is not a Jupyter notebook: it declares no integer nbformat",
        )),
    }
}

#[cfg(test)]
mod tests;
