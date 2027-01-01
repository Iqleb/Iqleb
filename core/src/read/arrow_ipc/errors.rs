use arrow::error::ArrowError;
use std::any::Any;
use std::path::Path;

use crate::convert::admission::{MAX_BATCH_BYTES, MIB};
use crate::convert::resources::{memory_share, process_resources};
use crate::{Detail, IqlebError, Ours};

const FORMAT: &str = "Arrow IPC (Feather)";
const DECODE_CEILING: usize = 1024 * MIB;
const PEAK: (u128, u128) = (3, 2);
const EXPANSION_SHARE_DIVISOR: usize = 8;
pub(super) const DAMAGED_FOOTER: &str = "the footer or schema of the Arrow IPC file is damaged";
pub(super) const DAMAGED_MESSAGE: &str =
    "the metadata of a record batch in the Arrow IPC file is damaged";
const DAMAGED_BUFFER: &str = "a compressed buffer in the Arrow IPC file is damaged";
pub(super) const DAMAGED_COLUMN: &str =
    "the data of a column in the Arrow IPC file is inconsistent";
pub(super) const DAMAGED_TYPE: &str =
    "a column in the schema has a type that Arrow does not define";
pub(super) const DAMAGED_CONTENT: &str = "the contents of the Arrow IPC file are damaged";
const CUT_SHORT: &str = "the file ends before a record batch does";
const OTHER_BYTE_ORDER: &str = "the file was written with a byte order Iqleb does not read";

pub(super) fn refuse(path: &Path, detail: &str) -> IqlebError {
    IqlebError::InvalidData {
        path: path.display().to_string(),
        expected: Detail::name(FORMAT),
        detail: Detail::ours(Ours::ArrowIpcDamaged {
            message: detail.to_string(),
        }),
    }
}

pub(super) fn ends_early(path: &Path) -> IqlebError {
    IqlebError::InvalidData {
        path: path.display().to_string(),
        expected: Detail::name(FORMAT),
        detail: Detail::ours(Ours::FileEndsEarly),
    }
}

pub(super) fn legacy_compression(path: &Path) -> IqlebError {
    IqlebError::ReadFailed {
        path: path.display().to_string(),
        detail: Detail::ours(Ours::InputVariantUnsupported {
            message: "it was compressed by pyarrow 0.17, before the Arrow format had a compression field, and Iqleb does not read that layout — save it again with pyarrow 1.0 or later.".to_string(),
        }),
    }
}

pub(super) fn library_refusal(path: &Path, error: ArrowError) -> IqlebError {
    let detail = match error {
        ArrowError::IoError(_, source) if crate::error::is_out_of_descriptors(&source) => {
            return IqlebError::io(path, source);
        }
        ArrowError::IoError(text, source) => match (source.raw_os_error(), source.kind()) {
            (Some(_), _) => return IqlebError::read(path, ArrowError::IoError(text, source)),
            (None, std::io::ErrorKind::UnexpectedEof) => CUT_SHORT,
            _ => DAMAGED_BUFFER,
        },
        ArrowError::IpcError(text) if text.to_lowercase().contains("compressed") => DAMAGED_BUFFER,
        ArrowError::NotYetImplemented(text) if text.contains("compression type") => DAMAGED_BUFFER,
        ArrowError::IpcError(text) if text.contains("endianness") => OTHER_BYTE_ORDER,
        ArrowError::IpcError(_) => DAMAGED_MESSAGE,
        ArrowError::ParseError(_) => DAMAGED_FOOTER,
        _ => DAMAGED_COLUMN,
    };
    refuse(path, detail)
}

pub(super) fn panic_refusal(path: &Path, text: &str) -> IqlebError {
    let named = text
        .strip_prefix("not implemented: Type ")
        .and_then(|rest| rest.strip_suffix(" not supported"));
    match named {
        Some(name) if name.starts_with("<UNKNOWN") || name == "NONE" => refuse(path, DAMAGED_TYPE),
        Some(name) => refuse(
            path,
            &format!("a column has the Arrow type {name}, which Iqleb does not read"),
        ),
        None if text.contains(" type with ") => refuse(path, DAMAGED_TYPE),
        None => refuse(path, DAMAGED_CONTENT),
    }
}

pub(super) fn decode_limit() -> usize {
    let share = memory_share() as u128 * PEAK.1 / PEAK.0;
    usize::try_from(share)
        .unwrap_or(usize::MAX)
        .clamp(MAX_BATCH_BYTES, DECODE_CEILING)
}

pub(super) fn expansion_limit() -> usize {
    (memory_share() / EXPANSION_SHARE_DIVISOR).clamp(MAX_BATCH_BYTES, DECODE_CEILING)
}

fn budget_hint(bytes: u64, (numerator, denominator): (u128, u128)) -> String {
    if bytes > DECODE_CEILING as u64 {
        return String::new();
    }
    let suggest = (u128::from(bytes) * numerator * process_resources().limits().1 as u128)
        .div_ceil(denominator * memory_share() as u128);
    format!(
        "set IQLEB_MEMORY_BUDGET_MB to {} or more, or ",
        suggest.div_ceil(MIB as u128)
    )
}

pub(super) fn over_limit(path: &Path, bytes: u64, limit: usize) -> IqlebError {
    IqlebError::NeedsMemory {
        path: path.display().to_string(),
        detail: Detail::batch_over_budget(format!(
            "a record batch decompresses to {} MiB, above the {} MiB that can be decoded at once; {}re-save with a smaller chunksize (e.g. pyarrow chunksize=16384)",
            bytes.div_ceil(MIB as u64),
            limit / MIB,
            budget_hint(bytes, PEAK)
        )),
    }
}

pub(super) fn over_expansion(path: &Path, column: &str, bytes: u128, limit: usize) -> IqlebError {
    let bytes = u64::try_from(bytes).unwrap_or(u64::MAX);
    IqlebError::NeedsMemory {
        path: path.display().to_string(),
        detail: Detail::batch_over_budget(format!(
            "the list view columns of a record batch, the largest of them '{column}', expand to {} MiB together when their slots are read as lists, above the {} MiB that can be held at once; {}re-save the column as a list, or with slots that do not share values",
            bytes.div_ceil(MIB as u64),
            limit / MIB,
            budget_hint(bytes, (EXPANSION_SHARE_DIVISOR as u128, 1))
        )),
    }
}

pub(super) fn panic_text(payload: &(dyn Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "non-string panic payload".to_string())
}
