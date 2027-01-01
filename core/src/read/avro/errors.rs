use super::blocks::{EmptyBlockWindow, MAX_EMPTY_BLOCK_BYTES};
use super::oversized::{self, Oversized};
use super::MAX_AVRO_ALLOCATION_BYTES;
use crate::convert::admission;
use crate::{Detail, IqlebError, Ours, TextUnit};
use apache_avro::error::Details;
use apache_avro::types::ValueKind;
use std::error::Error;
use std::io::ErrorKind;
use std::path::Path;

fn container_error(path: &Path, detail: Detail) -> IqlebError {
    IqlebError::InvalidData {
        path: path.display().to_string(),
        expected: Detail::name("an Avro object container file"),
        detail,
    }
}

fn damaged(path: &Path, detail: Ours) -> IqlebError {
    container_error(path, Detail::ours(detail))
}

pub(super) fn invalid(path: &Path, detail: impl ToString) -> IqlebError {
    container_error(path, Detail::avro_refused(detail))
}

pub(super) fn invalid_library(path: &Path, detail: impl ToString) -> IqlebError {
    container_error(path, Detail::foreign(detail))
}

fn empty_block_window(path: &Path, error: &apache_avro::Error) -> Option<IqlebError> {
    let source = error.details().source()?.downcast_ref::<std::io::Error>()?;
    let window = source.get_ref()?.downcast_ref::<EmptyBlockWindow>()?;
    Some(admission::too_large(
        path,
        "an Avro zero-record block",
        usize::try_from(window.0).unwrap_or(usize::MAX),
        MAX_EMPTY_BLOCK_BYTES as usize,
    ))
}

pub(super) fn header_error(path: &Path, error: apache_avro::Error) -> IqlebError {
    match error.details() {
        Details::CodecNotSupported(codec) => read_failed(
            path,
            format!(
                "the Avro codec '{codec}' isn't supported — Iqleb reads null, deflate, snappy and zstandard."
            ),
        ),
        Details::HeaderMagic => invalid_library(path, error),
        Details::GetAvroSchemaFromMap => super::schema_depth::too_deep(path)
            .unwrap_or_else(|| damaged(path, Ours::AvroHeaderDamaged)),
        Details::MapKeyType(ValueKind::Null) => damaged(path, Ours::FileEndsEarly),
        details if io_kind(details) == Some(ErrorKind::UnexpectedEof) => {
            damaged(path, Ours::FileEndsEarly)
        }
        Details::ReadHeader(..)
        | Details::ReadMarker(..)
        | Details::ReadBytes(..)
        | Details::ReadString(..)
        | Details::ReadIntoBuf(..)
        | Details::ReadVariableIntegerBytes(..)
        | Details::ConvertI64ToUsize(..)
        | Details::IntegerOverflow
        | Details::ConvertToUtf8(..)
        | Details::ConvertToUtf8Error(..)
        | Details::MapKeyType(..)
        | Details::MemoryAllocation { .. } => damaged(path, Ours::AvroHeaderDamaged),
        _ => damaged(path, Ours::AvroSchemaDamaged),
    }
}

pub(super) fn read_error(path: &Path, error: apache_avro::Error) -> IqlebError {
    if let Some(refusal) = empty_block_window(path, &error) {
        return refusal;
    }
    match error.details() {
        Details::MemoryAllocation { desired, maximum } if *maximum == MAX_AVRO_ALLOCATION_BYTES => {
            let mebibytes = |bytes: usize| format!("{:.1} MiB", bytes as f64 / 1_048_576.0);
            let limit = format!("{} MiB", MAX_AVRO_ALLOCATION_BYTES / 1_048_576);
            let detail = match oversized::oversized_value(path) {
                Some(Oversized::Value(bytes)) => Detail::ours(Ours::AvroValueOverLimit {
                    size: mebibytes(bytes),
                    limit,
                }),
                Some(Oversized::Items(items)) => Detail::avro_refused(format!(
                    "an Avro array or map declares {items} items, more than Iqleb reads at once, \
                     so the file cannot be converted"
                )),
                Some(Oversized::NotUtf8 { .. } | Oversized::Declared { .. }) | None => {
                    Detail::ours(Ours::AvroAllocationLimit {
                        size: desired.map(mebibytes),
                        limit,
                    })
                }
            };
            IqlebError::ReadFailed {
                path: path.display().to_string(),
                detail,
            }
        }
        Details::ConvertToUtf8(..) | Details::ConvertToUtf8Error(..) => {
            match oversized::invalid_text(path) {
                Some(Oversized::NotUtf8 { column, row }) => IqlebError::ReadFailed {
                    path: path.display().to_string(),
                    detail: Detail::ours(Ours::ColumnTextNotUtf8 {
                        column,
                        place: Some((TextUnit::Row, row)),
                    }),
                },
                _ => IqlebError::read(path, error),
            }
        }
        Details::SnappyCrc32 { .. }
        | Details::GetSnappyDecompressLen(..)
        | Details::BadSnappyLength(..)
        | Details::SnappyDecompress(..)
        | Details::DeflateDecompress(..)
        | Details::ZstdDecompress(..)
        | Details::GetBlockMarker
        | Details::ConvertI64ToUsize(..)
        | Details::ConvertI32ToUsize(..)
        | Details::IntegerOverflow
        | Details::ZagI32(..)
        | Details::BoolValue(..)
        | Details::GetEnumValue { .. }
        | Details::GetEnumUnknownIndexValue
        | Details::GetUnionVariant { .. }
        | Details::ReadBlock => damaged(path, Ours::AvroDataBlockDamaged),
        Details::ReadVariableIntegerBytes(source) if source.kind() == ErrorKind::Other => {
            damaged(path, Ours::AvroDataBlockDamaged)
        }
        Details::ReadIntoBuf(source) | Details::ReadBlockMarker(source)
            if source.kind() == ErrorKind::UnexpectedEof =>
        {
            damaged(path, Ours::FileEndsEarly)
        }
        Details::ReadVariableIntegerBytes(source)
        | Details::ReadBytes(source)
        | Details::ReadDouble(source)
        | Details::ReadFloat(source)
        | Details::ReadDuration(source)
        | Details::ReadFixed(source, _)
            if source.kind() == std::io::ErrorKind::UnexpectedEof =>
        {
            damaged(path, Ours::AvroDataBlockDamaged)
        }
        details if in_house_io_text(details) => {
            IqlebError::read_ours(path, error.to_string(), Detail::avro_refused)
        }
        _ => IqlebError::read(path, error),
    }
}

fn in_house_io_text(details: &Details) -> bool {
    details
        .source()
        .and_then(|source| source.downcast_ref::<std::io::Error>())
        .is_some_and(|source| {
            source.raw_os_error().is_none() && source.kind() == ErrorKind::InvalidData
        })
}

fn io_kind(details: &Details) -> Option<ErrorKind> {
    let source = details.source()?.downcast_ref::<std::io::Error>()?;
    Some(source.kind())
}

pub(super) fn read_failed(path: &Path, message: String) -> IqlebError {
    IqlebError::ReadFailed {
        path: path.display().to_string(),
        detail: Detail::ours(Ours::InputVariantUnsupported { message }),
    }
}
