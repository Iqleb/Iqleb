use std::path::Path;

use crate::archive::{
    self, ArchiveFormat, ArchiveLimits, ArchiveOptions, ArchiveProgress, ArchiveRequest,
};
use crate::cancel::ConversionCancellation;
use crate::detail::{Detail, Ours};
use crate::format::{allowed_outputs, InputFormat, OutputFormat};
use crate::note::Note;
use crate::progress::Progress;
use crate::IqlebError;

use super::entry::plain_report;
use super::{check_output_compression, ConvertOptions, ConvertReport, OnExisting};

const UNNAMED_ENTRY: &str = "data";

fn archive_format(format: InputFormat) -> Option<ArchiveFormat> {
    match format {
        InputFormat::Zip => Some(ArchiveFormat::Zip),
        InputFormat::Tar => Some(ArchiveFormat::Tar),
        InputFormat::TarGz => Some(ArchiveFormat::TarGz),
        InputFormat::TarZst => Some(ArchiveFormat::TarZst),
        InputFormat::TarXz => Some(ArchiveFormat::TarXz),
        InputFormat::TarBz2 => Some(ArchiveFormat::TarBz2),
        InputFormat::Gzip => Some(ArchiveFormat::Gzip),
        InputFormat::Zstd => Some(ArchiveFormat::Zstd),
        InputFormat::Xz => Some(ArchiveFormat::Xz),
        InputFormat::Bzip2 => Some(ArchiveFormat::Bzip2),
        InputFormat::Lz4 => Some(ArchiveFormat::Lz4),
        InputFormat::SevenZ => Some(ArchiveFormat::SevenZ),
        InputFormat::Cab => Some(ArchiveFormat::Cab),
        InputFormat::Iso => Some(ArchiveFormat::Iso),
        _ => None,
    }
}

fn target_format(to: OutputFormat) -> Option<ArchiveFormat> {
    match to {
        OutputFormat::Zip => Some(ArchiveFormat::Zip),
        OutputFormat::Tar => Some(ArchiveFormat::Tar),
        OutputFormat::TarGz => Some(ArchiveFormat::TarGz),
        OutputFormat::TarZst => Some(ArchiveFormat::TarZst),
        OutputFormat::TarXz => Some(ArchiveFormat::TarXz),
        OutputFormat::TarBz2 => Some(ArchiveFormat::TarBz2),
        OutputFormat::SevenZ => Some(ArchiveFormat::SevenZ),
        OutputFormat::Gz => Some(ArchiveFormat::Gzip),
        OutputFormat::Zst => Some(ArchiveFormat::Zstd),
        OutputFormat::Xz => Some(ArchiveFormat::Xz),
        OutputFormat::Bz2 => Some(ArchiveFormat::Bzip2),
        OutputFormat::Lz4 => Some(ArchiveFormat::Lz4),
        _ => None,
    }
}

pub(crate) fn archive_input_format(
    input: &Path,
    format: InputFormat,
) -> Result<ArchiveFormat, IqlebError> {
    let declared = archive_format(format).ok_or(IqlebError::UnsupportedConversion {
        from: format,
        to: OutputFormat::Zip,
    })?;
    if declared.is_single_file() {
        return Ok(declared);
    }
    let found = archive::detect(input)
        .map_err(|e| IqlebError::io(input, e))?
        .unwrap_or(declared);
    let (actual, extension) = match found {
        ArchiveFormat::Cab if declared != found => ("CAB", "cab"),
        ArchiveFormat::Iso if declared != found => ("ISO", "iso"),
        _ => return Ok(found),
    };
    Err(IqlebError::read_detail(
        input,
        Detail::ours(Ours::ImageHoldsOtherFormat {
            actual: actual.into(),
            extension: extension.into(),
        }),
    ))
}

fn progress_of(snapshot: ArchiveProgress, input_bytes: u64) -> Progress {
    let done = match snapshot.bytes_total {
        Some(total) if total > 0 => {
            (snapshot.bytes_done as f64 / total as f64 * input_bytes as f64) as u64
        }
        _ => snapshot.bytes_done.min(input_bytes),
    };
    Progress {
        rows: 0,
        bytes_read: Some(done.min(input_bytes)),
        total_bytes: input_bytes,
        total_rows: None,
    }
}

pub(super) fn convert_archive_file(
    input: &Path,
    output: &Path,
    format: InputFormat,
    options: &ConvertOptions,
    on_existing: OnExisting,
    cancellation: &ConversionCancellation,
    mut progress: impl FnMut(Progress),
) -> Result<ConvertReport, IqlebError> {
    let unsupported = || IqlebError::UnsupportedConversion {
        from: format,
        to: options.to,
    };
    if !allowed_outputs(format).contains(&options.to) {
        return Err(unsupported());
    }
    let target = target_format(options.to).ok_or_else(unsupported)?;
    check_output_compression(output, options.to)?;
    let source = archive_input_format(input, format)?;
    let input_bytes = std::fs::metadata(input)
        .map_err(|e| IqlebError::io(input, e))?
        .len();
    let limits = ArchiveLimits::default();
    let named = if options.input_stands_alone {
        Path::new(UNNAMED_ENTRY)
    } else {
        input
    };
    let mut reader = archive::open_reader_named(source, input, named, &limits, cancellation)
        .map_err(|error| archive::read_failure(input, error))?;
    let mut writer = archive::writer(target).ok_or_else(unsupported)?;
    let archive_options = ArchiveOptions {
        level: options.archive_level,
        fail_on_loss: options.fail_on_loss,
    };
    let request = ArchiveRequest {
        on_existing,
        ..ArchiveRequest::new(input, output, &archive_options, &limits, cancellation)
    };
    let report = archive::repack(&request, &mut reader, &mut writer, |snapshot| {
        progress(progress_of(snapshot, input_bytes));
    })?;
    let notes = report
        .notes
        .iter()
        .map(|note| Note::new(note.text(), note.detail()));
    Ok(plain_report(report.input_bytes, report.output_bytes, notes))
}
