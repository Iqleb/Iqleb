use arrow::csv::reader::Format;
use std::io::Read;
use std::path::Path;

use super::super::{TextInput, TextSource};
use crate::format::{CsvOptions, InputFormat};
use crate::IqlebError;

pub(crate) fn fixed_delimiter(format: InputFormat) -> Option<u8> {
    match format {
        InputFormat::Csv => Some(b','),
        InputFormat::Tsv => Some(b'\t'),
        InputFormat::Psv => Some(b'|'),
        _ => None,
    }
}

pub(super) fn delimiter_for(
    path: &Path,
    format: InputFormat,
    csv: &CsvOptions,
) -> Result<u8, IqlebError> {
    match fixed_delimiter(format) {
        Some(own) if !csv.detect_delimiter => Ok(own),
        Some(own) => Ok(crate::sniff::detected_delimiter(path, own, csv)
            .ok()
            .flatten()
            .unwrap_or(own)),
        None => Ok(match crate::sniff::sniff_file(path, None, csv)? {
            crate::sniff::TxtSniff::Delimited(delimiter) => delimiter,
            _ => b',',
        }),
    }
}

pub(super) fn declared_delimiter(
    path: &Path,
    format: InputFormat,
    csv: &CsvOptions,
    directive: Option<&crate::sniff::SepDirective>,
) -> Result<u8, IqlebError> {
    match (csv.delimiter, directive) {
        (Some(delimiter), _) => Ok(delimiter),
        (None, Some(directive)) => Ok(directive.delimiter),
        (None, None) => delimiter_for(path, format, csv),
    }
}

pub fn delimiter_in_use(
    path: &Path,
    format: InputFormat,
    csv: &CsvOptions,
) -> Result<Option<u8>, IqlebError> {
    if csv.fixed_widths.is_some()
        || !matches!(
            format,
            InputFormat::Csv | InputFormat::Tsv | InputFormat::Psv | InputFormat::Txt
        )
    {
        return Ok(None);
    }
    let directive = crate::sniff::sep_directive(path, csv)?;
    declared_delimiter(path, format, csv, directive.as_ref()).map(Some)
}

pub fn check_dialect(path: &Path, format: InputFormat, csv: &CsvOptions) -> Result<(), IqlebError> {
    let directive = crate::sniff::sep_directive(path, csv)?;
    csv.validate_dialect(declared_delimiter(path, format, csv, directive.as_ref())?)
}

pub(super) fn delimited(path: &Path, csv: &CsvOptions) -> TextSource {
    match &csv.fixed_widths {
        Some(layout) => TextSource::FixedWidth(csv.input_encoding(path), layout.clone()),
        None => TextSource::Delimited(csv.input_encoding(path)),
    }
}

pub(super) fn skip_directive(
    mut input: TextInput,
    directive_len: u64,
    path: &Path,
) -> Result<TextInput, IqlebError> {
    std::io::copy(
        &mut (&mut input.reader).take(directive_len),
        &mut std::io::sink(),
    )
    .map_err(|e| input.trip.promote(IqlebError::io(path, e)))?;
    Ok(input)
}

pub(super) fn arrow_format(csv: &CsvOptions, delimiter: u8) -> Result<Format, IqlebError> {
    csv.validate_dialect(delimiter)?;
    let mut format = Format::default()
        .with_header(csv.has_header)
        .with_delimiter(delimiter);
    if let Some(quote) = csv.quote {
        format = format.with_quote(quote);
    }
    if let Some(escape) = csv.escape {
        format = format.with_escape(escape);
    }
    if let Some(comment) = csv.comment {
        format = format.with_comment(comment);
    }
    Ok(format)
}
