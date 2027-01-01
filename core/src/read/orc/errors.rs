use arrow::error::ArrowError;
use orc_rust::error::OrcError;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use crate::convert::admission::MAX_BATCH_BYTES;
use crate::{Detail, IqlebError, Ours, TextUnit};

pub(super) fn invalid(path: &Path, detail: impl Into<String>) -> IqlebError {
    IqlebError::InvalidData {
        path: path.display().to_string(),
        expected: Detail::name("ORC file"),
        detail: Detail::read_refused(detail.into()),
    }
}

pub(super) fn lzo_unsupported(path: &Path) -> IqlebError {
    IqlebError::ReadFailed {
        path: path.display().to_string(),
        detail: Detail::ours(Ours::OrcCodecUnsupported {
            codec: "LZO".into(),
        }),
    }
}

pub(super) fn undecodable(path: &Path) -> IqlebError {
    let detail = if ends_with_magic(path) {
        Ours::OrcUndecodable
    } else {
        Ours::FileEndsEarly
    };
    IqlebError::InvalidData {
        path: path.display().to_string(),
        expected: Detail::name("ORC file"),
        detail: Detail::ours(detail),
    }
}

fn ends_with_magic(path: &Path) -> bool {
    const POSTSCRIPT_MAGIC: &[u8] = b"\x82\xf4\x03\x03ORC";
    const WINDOW: u64 = 64 * 1024;
    let mut tail = Vec::new();
    File::open(path)
        .and_then(|file| {
            let start = file.metadata()?.len().saturating_sub(WINDOW);
            let mut clone = file.try_clone()?;
            clone.seek(SeekFrom::Start(start))?;
            clone.read_to_end(&mut tail).map(|_| ())
        })
        .map_or(true, |()| {
            tail.windows(POSTSCRIPT_MAGIC.len() + 1)
                .any(|window| window.starts_with(POSTSCRIPT_MAGIC))
        })
}

fn is_element_limit(error: &ArrowError) -> bool {
    error.to_string().contains("element limit")
}

pub(super) fn names_column(path: &Path, error: &ArrowError) -> bool {
    is_damage(error) && !is_element_limit(error) && ends_with_magic(path)
}

pub(super) fn column_undecodable(path: &Path, column: String) -> IqlebError {
    IqlebError::InvalidData {
        path: path.display().to_string(),
        expected: Detail::name("ORC file"),
        detail: Detail::ours(Ours::OrcColumnUndecodable { column }),
    }
}

pub(super) fn read_error(path: &Path, error: ArrowError) -> IqlebError {
    if is_element_limit(&error) {
        return IqlebError::NeedsMemory {
            path: path.display().to_string(),
            detail: Detail::batch_over_budget(format!(
                "a batch of text or binary values is above the {} MiB limit; re-save the file with shorter values or smaller stripes",
                MAX_BATCH_BYTES / (1024 * 1024)
            )),
        };
    }
    orc_error(path, &error)
}

pub(super) fn is_text_error(error: &(dyn std::error::Error + 'static)) -> bool {
    if let Some(OrcError::Arrow { source, .. }) = error.downcast_ref::<OrcError>() {
        return is_text_error(source);
    }
    match error.downcast_ref::<ArrowError>() {
        Some(ArrowError::ExternalError(inner)) => is_text_error(inner.as_ref()),
        Some(ArrowError::InvalidArgumentError(message)) => message.contains("non UTF-8 data"),
        _ => false,
    }
}

pub(super) fn text_refusal(path: &Path, column: String, stripe: usize) -> IqlebError {
    IqlebError::ReadFailed {
        path: path.display().to_string(),
        detail: Detail::ours(Ours::ColumnTextNotUtf8 {
            column,
            place: Some((TextUnit::Stripe, stripe as u64)),
        }),
    }
}

pub(super) fn is_damage(error: &(dyn std::error::Error + 'static)) -> bool {
    if let Some(error) = error.downcast_ref::<OrcError>() {
        return match error {
            OrcError::UnsupportedTypeVariant { .. } => false,
            OrcError::OutOfSpec { .. } => true,
            OrcError::IoError { source, .. } => source.raw_os_error().is_none(),
            _ => true,
        };
    }
    if let Some(source) = error.downcast_ref::<io::Error>() {
        return source.raw_os_error().is_none();
    }
    match error.downcast_ref::<ArrowError>() {
        Some(ArrowError::IoError(_, source)) => source.raw_os_error().is_none(),
        Some(ArrowError::ExternalError(inner)) => is_damage(inner.as_ref()),
        _ => true,
    }
}

pub(super) fn orc_error(path: &Path, error: &(dyn std::error::Error + 'static)) -> IqlebError {
    if is_damage(error) {
        undecodable(path)
    } else {
        IqlebError::read(path, error)
    }
}
