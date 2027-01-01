use std::collections::HashSet;
use std::path::Path;

use super::run::delimited;
use super::stream::stream_once;
use super::{pipelined, process_resources, ConvertOptions};
use crate::cancel::ConversionCancellation;
use crate::format::{CsvOptions, InputFormat};
use crate::note::Note;
use crate::{read, IqlebError};

const SCAN_AFTER_FAILURES: usize = 2;

fn scan_late_columns(
    input: &Path,
    format: InputFormat,
    csv: &CsvOptions,
    late: &read::csv::LateColumns,
    cancellation: &ConversionCancellation,
) -> Vec<IqlebError> {
    read::csv::later_failures((input, format), csv, &late.forced, |source| {
        pipelined(input, source, cancellation, |mut source| {
            source.batches.try_for_each(|batch| batch.map(drop))
        })
    })
    .unwrap_or_default()
}

pub(super) fn retrying_late_columns<T>(
    input: &Path,
    format: InputFormat,
    csv: &CsvOptions,
    cancellation: &ConversionCancellation,
    mut attempt: impl FnMut(&[String]) -> Result<T, IqlebError>,
) -> Result<(T, read::csv::LateColumns), IqlebError> {
    let recoverable = delimited(format);
    let planned = if recoverable {
        Some(read::text_parallel::stamp(input)?)
    } else {
        None
    };
    let mut late = read::csv::LateColumns::default();
    let mut failures = 0;
    loop {
        match attempt(&late.forced) {
            Ok(result) => return Ok((result, late)),
            Err(error) if recoverable && late.absorb(&error, |_| true) => {
                #[cfg(test)]
                read::text_parallel::after_first_pass();
                failures += 1;
                if failures == SCAN_AFTER_FAILURES {
                    for later in scan_late_columns(input, format, csv, &late, cancellation) {
                        late.absorb(&later, |_| true);
                    }
                }
                if let Some(planned) = &planned {
                    read::text_parallel::ensure_unchanged(input, planned)?;
                }
            }
            Err(error) => return Err(error),
        }
    }
}

pub(super) fn declared_fallbacks(
    input: &Path,
    options: &ConvertOptions,
    cancellation: &ConversionCancellation,
) -> (Vec<String>, Vec<Note>) {
    let declared_names: HashSet<&str> = options
        .csv
        .column_types
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    let declared = |column: &String| read::csv::contains(&declared_names, &column.as_str());
    let format = InputFormat::from_path(input)
        .ok()
        .and_then(|format| {
            crate::sniff::refine_format_for(input, format, &options.csv, Some(options.to)).ok()
        })
        .filter(|format| !options.csv.column_types.is_empty() && delimited(*format));
    let Some(format) = format else {
        return (Vec::new(), Vec::new());
    };
    let mut late = read::csv::LateColumns::default();
    let mut failures = 0;
    while let Err(error) = stream_once(
        input,
        options,
        &mut std::io::sink(),
        cancellation,
        &mut |_| {},
        &late.forced,
        Vec::new(),
    ) {
        if !late.absorb(&error, declared) {
            break;
        }
        failures += 1;
        if failures == SCAN_AFTER_FAILURES {
            let scanned = process_resources()
                .acquire(input, options.to, cancellation)
                .map(|_permit| scan_late_columns(input, format, &options.csv, &late, cancellation))
                .unwrap_or_default();
            for later in scanned {
                late.absorb(&later, declared);
            }
        }
    }
    let notes = if late.forced.is_empty() {
        Vec::new()
    } else {
        read::csv::fallback_notes((input, format), &options.csv, &late)
    };
    (late.forced, notes)
}

/// Bytes a complete-schema scan adds to a conversion's work. The scan reads the same input the
/// decode pass then reads, so progress is reported against both traversals instead of filling
/// once for the scan and again for the decode.
pub(super) fn scan_bytes(format: InputFormat, input_bytes: u64) -> u64 {
    if read::rescans_for_complete_schema(format) {
        input_bytes
    } else {
        0
    }
}
