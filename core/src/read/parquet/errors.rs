use arrow::error::ArrowError;
use parquet::errors::ParquetError;
use parquet::file::metadata::ParquetMetaDataReader;
use std::fs::File;
use std::path::Path;

use super::pages::guarded;
use super::schema::wide_integer;
use crate::{Detail, IqlebError, Ours, ParquetStage};

pub(super) fn page_error(path: &Path, error: ArrowError) -> IqlebError {
    if let ArrowError::ParquetError(message) = &error {
        if let Some(source) = crate::error::out_of_descriptors_cause(message) {
            return IqlebError::io(path, source);
        }
        if let Some(refusal) = codec_refusal(path, message) {
            return refusal;
        }
        if !message.starts_with("NYI: ") && !message.contains("non UTF-8 data") {
            return IqlebError::InvalidData {
                path: path.display().to_string(),
                expected: Detail::name("Parquet"),
                detail: Detail::ours(Ours::ParquetDataPageDamaged),
            };
        }
    }
    IqlebError::read(path, error)
}

fn codec_refusal(path: &Path, message: &str) -> Option<IqlebError> {
    let codec = message
        .strip_prefix("NYI: The codec type ")?
        .strip_suffix(" is not supported yet")?;
    Some(IqlebError::ReadFailed {
        path: path.display().to_string(),
        detail: Detail::ours(Ours::ParquetCodecUnsupported {
            codec: codec.to_owned(),
        }),
    })
}

pub(super) fn wide_integer_refusal(path: &Path, error: IqlebError) -> IqlebError {
    let panicked = matches!(
        &error,
        IqlebError::InvalidData { detail: Detail::Ours(ours), .. }
            if matches!(**ours, Ours::ParquetPanicked { what: ParquetStage::FooterDecode })
    );
    if !panicked {
        return error;
    }
    guarded(path, ParquetStage::FooterDecode, || {
        let file = File::open(path).map_err(|e| IqlebError::io(path, e))?;
        let metadata = ParquetMetaDataReader::new().parse_and_finish(&file);
        Ok(metadata
            .ok()
            .and_then(|metadata| wide_integer(metadata.file_metadata())))
    })
    .ok()
    .flatten()
    .map_or(error, |(column, bits)| IqlebError::ReadFailed {
        path: path.display().to_string(),
        detail: Detail::ours(Ours::ParquetWideInteger { column, bits }),
    })
}

fn unsupported_feature(message: &str) -> Option<Ours> {
    if message == "Unexpected Encoding 10" {
        return Some(Ours::ParquetEncodingUnsupported {
            encoding: "ALP".to_owned(),
        });
    }
    let (_, rest) = message
        .strip_prefix("Cannot annotate Timestamp(")?
        .split_once(") from FIXED_LEN_BYTE_ARRAY for field '")?;
    Some(Ours::ParquetFlbaTimestamp {
        column: rest.strip_suffix('\'')?.to_owned(),
    })
}

pub(super) fn footer_error(path: &Path, error: ParquetError) -> IqlebError {
    if let Some(ours) = match &error {
        ParquetError::General(message) => unsupported_feature(message),
        _ => None,
    } {
        return IqlebError::ReadFailed {
            path: path.display().to_string(),
            detail: Detail::ours(ours),
        };
    }
    if let ParquetError::External(source) = &error {
        let code = source
            .downcast_ref::<std::io::Error>()
            .filter(|io| crate::error::is_out_of_descriptors(io))
            .and_then(std::io::Error::raw_os_error);
        if let Some(code) = code {
            return IqlebError::io(path, std::io::Error::from_raw_os_error(code));
        }
    }
    let detail = match &error {
        ParquetError::EOF(_) => Detail::ours(Ours::ParquetFileEndsBeforeFooter),
        ParquetError::ArrowError(message)
            if message.contains("ARROW:schema")
                || message.starts_with("incompatible arrow schema")
                || message == "the message is not Arrow Schema" =>
        {
            Detail::ours(Ours::ParquetArrowSchemaDamaged)
        }
        ParquetError::General(_) => Detail::ours(Ours::ParquetFooterDamaged),
        ParquetError::External(source)
            if source.is::<std::str::Utf8Error>() || source.is::<std::string::FromUtf8Error>() =>
        {
            Detail::ours(Ours::ParquetFooterDamaged)
        }
        _ => Detail::foreign(error),
    };
    IqlebError::InvalidData {
        path: path.display().to_string(),
        expected: Detail::name("Parquet"),
        detail,
    }
}
