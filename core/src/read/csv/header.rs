use std::io::{BufReader, Read};
use std::path::Path;

use crate::convert::admission::too_large;
use crate::convert::resources::process_resources;

use super::super::dimensions::group_digits;
use super::super::{open_text, TextInput};
use crate::format::CsvOptions;
use crate::IqlebError;

use super::dialect::{declared_delimiter, delimited, skip_directive};
use super::quotes::record_limit;
use crate::format::InputFormat;

pub(super) fn admit_header_columns(
    path: &Path,
    csv: &CsvOptions,
    delimiter: u8,
    directive_len: u64,
) -> Result<(), IqlebError> {
    let TextInput { reader, .. } =
        skip_directive(open_text(path, delimited(path, csv))?, directive_len, path)?;
    let (columns, name_bytes) = header_columns(reader.take(record_limit() as u64), csv, delimiter);
    let state = columns.saturating_mul(COLUMN_STATE_BYTES);
    let budget = column_budget();
    if state > budget {
        return Err(too_large(
            path,
            &format!("{} delimited-text columns", group_digits(columns as u64)),
            state,
            budget,
        ));
    }
    let bytes = state.saturating_add(name_bytes.saturating_mul(NAME_COPIES));
    let budget = name_budget();
    if bytes > budget {
        return Err(too_large(
            path,
            &format!(
                "{} bytes of delimited-text column names",
                group_digits(name_bytes as u64)
            ),
            bytes,
            budget,
        ));
    }
    Ok(())
}

pub(crate) fn declared_header_columns(
    path: &Path,
    format: InputFormat,
    csv: &CsvOptions,
) -> Option<usize> {
    let directive = crate::sniff::sep_directive(path, csv).ok()?;
    let directive_len = directive.as_ref().map_or(0, |d| d.len);
    let delimiter = declared_delimiter(path, format, csv, directive.as_ref()).ok()?;
    let TextInput { reader, .. } = skip_directive(
        open_text(path, delimited(path, csv)).ok()?,
        directive_len,
        path,
    )
    .ok()?;
    Some(header_columns(reader.take(record_limit() as u64), csv, delimiter).0)
}

pub(super) fn header_columns(reader: impl Read, csv: &CsvOptions, delimiter: u8) -> (usize, usize) {
    let quote = csv.quote.unwrap_or(b'"');
    let mut name_bytes = 0;
    let (mut columns, mut started, mut field_start) = (1, false, true);
    let (mut quoted, mut closed, mut escaped, mut commented) = (false, false, false, false);
    for byte in BufReader::new(reader).bytes().map_while(Result::ok) {
        let newline = byte == b'\n' || byte == b'\r';
        if commented || escaped || quoted {
            commented &= !newline;
            let closing = quoted && !escaped && byte == quote;
            let line_end = newline && !quoted && !escaped;
            name_bytes += usize::from(!(commented || line_end || closing));
            if escaped {
                escaped = false;
            } else if quoted && byte == quote {
                (quoted, closed) = (false, true);
            } else if quoted && csv.escape == Some(byte) {
                escaped = true;
            }
        } else if byte == quote && (field_start || closed) {
            name_bytes += usize::from(closed);
            (quoted, closed, field_start, started) = (true, false, false, true);
        } else if newline && started {
            break;
        } else if !newline {
            if !started && csv.comment == Some(byte) {
                commented = true;
                continue;
            }
            (started, closed) = (true, false);
            field_start = byte == delimiter;
            columns += usize::from(field_start);
            name_bytes += usize::from(!field_start);
        }
    }
    (columns, name_bytes)
}

pub(super) const COLUMN_STATE_BYTES: usize = 5 * 1024;

pub(super) const NAME_COPIES: usize = 9;

pub(super) const MAX_COLUMNS: usize = 104_857;

#[cfg(test)]
thread_local! {
    pub(super) static COLUMN_BUDGET: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    pub(super) static NAME_BUDGET: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

pub(super) fn column_budget() -> usize {
    #[cfg(test)]
    if let Some(budget) = COLUMN_BUDGET.get() {
        return budget;
    }
    process_resources()
        .limits()
        .1
        .min(MAX_COLUMNS * COLUMN_STATE_BYTES)
}

pub(super) fn name_budget() -> usize {
    #[cfg(test)]
    if let Some(budget) = NAME_BUDGET.get() {
        return budget;
    }
    process_resources().limits().1
}
