use arrow::array::{Array, StringArray};
use arrow::compute::kernels::cast_utils::Parser;
use arrow::csv::reader::Format;
use arrow::csv::ReaderBuilder;
use arrow::datatypes::Float64Type;
use arrow::datatypes::{DataType, Field, Schema};
use std::path::Path;
use std::sync::Arc;

use super::super::encoding::csv_read_error;
use super::super::{open_text, TextInput};
use crate::error::RejectedCell;
use crate::format::{CsvOptions, InputFormat};
use crate::{Detail, IqlebError, Ours};

use super::dialect::{delimited, skip_directive};
use super::line_scan::start_lines_of_records;
use super::quotes::{QuoteCheck, QuoteTrip};
use super::reader::{ByteBoundedReader, BATCH_BYTES};
use super::strict::{is_padded, is_zero_padded, rejects, strictness_rank};

pub(super) fn comma_guess_error(path: &Path, error: IqlebError) -> IqlebError {
    let IqlebError::ReadFailed {
        detail: Detail::Ours(ours),
        ..
    } = &error
    else {
        return error;
    };
    let Ours::CsvRowFieldCount {
        line,
        expected,
        found,
    } = **ours
    else {
        return error;
    };
    IqlebError::ReadFailed {
        path: path.display().to_string(),
        detail: Detail::csv_parse_refused(format!(
            "no delimiter (comma, tab, semicolon or pipe) recurs in the first lines, so the file was read as comma-delimited, and line {line} has {found} fields where {expected} expected. Pass --delimiter with a character that does not occur, such as --delimiter '|', to read each line as one column."
        )),
    }
}

pub(super) fn ragged_row_error(
    path: &Path,
    format: InputFormat,
    csv: &CsvOptions,
    delimiter: u8,
    arrow_format: &Format,
    directive_len: u64,
) -> Option<IqlebError> {
    let quotes = QuoteTrip::after_directive(directive_len);
    let TextInput { reader, trip } = skip_directive(
        open_text(path, delimited(path, csv)).ok()?,
        directive_len,
        path,
    )
    .ok()?;
    let (first_record, _) = arrow_format
        .infer_schema(QuoteCheck::new(reader, csv, delimiter, &quotes), Some(0))
        .ok()?;
    let schema = Arc::new(Schema::new(
        first_record
            .fields()
            .iter()
            .map(|f| Field::new(f.name(), DataType::Utf8, true))
            .collect::<Vec<_>>(),
    ));
    let TextInput { reader, .. } = skip_directive(
        open_text(path, delimited(path, csv)).ok()?,
        directive_len,
        path,
    )
    .ok()?;
    let mut decoder = ByteBoundedReader::new(
        {
            let schema = schema.clone();
            let arrow_format = arrow_format.clone();
            let has_header = csv.has_header;
            move |rows, first| {
                ReaderBuilder::new(schema.clone())
                    .with_format(arrow_format.clone().with_header(has_header && first))
                    .with_batch_size(rows)
                    .build_decoder()
            }
        },
        &schema,
        QuoteCheck::new(reader, csv, delimiter, &quotes),
        BATCH_BYTES,
    );
    let refused = decoder
        .find_map(Result::err)
        .map(|e| read_error(path, &schema, 0, e))
        .map(|refused| ragged_at_file_line(path, format, csv, refused))?;
    Some(trip.promote(quotes.promote(path, format, 0, refused)))
}

pub(super) fn ragged_at_file_line(
    path: &Path,
    format: InputFormat,
    csv: &CsvOptions,
    error: IqlebError,
) -> IqlebError {
    let IqlebError::ReadFailed {
        path: shown,
        detail: Detail::Ours(ours),
    } = &error
    else {
        return error;
    };
    let Ours::CsvRowFieldCount {
        line: record,
        expected,
        found,
    } = **ours
    else {
        return error;
    };
    let Some(&(_, line)) = start_lines_of_records(path, format, csv, &[record as u64])
        .as_deref()
        .and_then(<[_]>::first)
    else {
        return error;
    };
    IqlebError::ReadFailed {
        path: shown.clone(),
        detail: Detail::ours(Ours::CsvRowFieldCount {
            line: line as usize,
            expected,
            found,
        }),
    }
}

pub(crate) fn line_of_row(
    (path, format): (&Path, InputFormat),
    csv: &CsvOptions,
    row: u64,
) -> Option<u64> {
    let record = row + u64::from(csv.has_header);
    start_lines_of_records(path, format, csv, &[record])?
        .first()
        .map(|&(_, line)| line)
}

pub(crate) fn cell_at_file_line(
    (path, format): (&Path, InputFormat),
    csv: &CsvOptions,
    error: IqlebError,
) -> IqlebError {
    let IqlebError::ExcelCellLength {
        path: shown,
        column,
        position,
        row: row @ 1..,
        line: None,
        length,
    } = error
    else {
        return error;
    };
    let line = line_of_row((path, format), csv, row);
    IqlebError::ExcelCellLength {
        path: shown,
        column,
        position,
        row,
        line,
        length,
    }
}

pub(super) fn first_rejected(
    texts: &[Option<&StringArray>],
    quoted: &[bool],
    schema: &Schema,
    first_line: usize,
    from: usize,
) -> Option<(usize, Vec<usize>, IqlebError)> {
    let rows = texts.iter().flatten().map(|t| t.len()).max().unwrap_or(0);
    (from..rows).find_map(|row| {
        let mut hits: Vec<(usize, &Field, &str)> =
            texts
                .iter()
                .zip(schema.fields())
                .zip(quoted)
                .enumerate()
                .filter_map(|(at, ((text, field), quoted))| {
                    let text = (*text)?;
                    let value = text.is_valid(row).then(|| text.value(row))?;
                    (rejects(field.data_type(), value) || (*quoted && is_padded(value)))
                        .then_some((at, field.as_ref(), value))
                })
                .collect();
        hits.sort_by_key(|(_, field, _)| strictness_rank(field.data_type()));
        let &(_, field, value) = hits.first()?;
        let kind = match field.data_type() {
            DataType::Date32 => "a date",
            DataType::Timestamp(..) => "a timestamp",
            DataType::Float64 if is_zero_padded(value.trim_ascii()) => {
                "a number without dropping its leading zeros"
            }
            DataType::Float64 if Float64Type::parse(value).is_some() => {
                "a number without rounding it"
            }
            DataType::Float64 => "a number",
            _ => "an integer",
        };
        let mut rejected: Vec<RejectedCell> = hits
            .iter()
            .map(|&(position, f, v)| RejectedCell {
                position,
                column: f.name().clone(),
                value: v.to_owned(),
            })
            .collect();
        rejected.sort_by_key(|cell| cell.position);
        let error = IqlebError::ValueOutOfRange {
            column: field.name().clone(),
            also: hits[1..].iter().map(|(_, f, _)| f.name().clone()).collect(),
            rejected,
            detail: Detail::csv_parse_refused(format!(
                "Cannot parse '{value}' as {kind} at line {}",
                first_line + row
            )),
        };
        Some((row, hits.iter().map(|(at, _, _)| *at).collect(), error))
    })
}

pub(super) fn read_error(
    path: &Path,
    schema: &Schema,
    records_before: usize,
    e: arrow::error::ArrowError,
) -> IqlebError {
    let message = e.to_string();
    let names: Vec<String> = schema.fields().iter().map(|f| f.name().clone()).collect();
    match error_column_index(&message).zip(parse_error_column(&message, &names)) {
        Some((index, column)) => {
            let others = failing_cells(&message, schema, &column);
            let mut rejected: Vec<RejectedCell> = others
                .iter()
                .map(|&(position, f, v)| RejectedCell {
                    position,
                    column: f.name().clone(),
                    value: v.to_owned(),
                })
                .chain(parsed_value(&message).map(|value| RejectedCell {
                    position: index,
                    column: column.clone(),
                    value: value.to_owned(),
                }))
                .collect();
            rejected.sort_by_key(|cell| cell.position);
            IqlebError::ValueOutOfRange {
                also: also_failing(&message, schema, &column),
                column,
                rejected,
                detail: Detail::foreign(shift_line(&message, records_before + 1)),
            }
        }
        None => csv_read_error(path, shift_line(&message, records_before)),
    }
}

pub(super) fn parsed_value(message: &str) -> Option<&str> {
    let rest = [
        "Cannot parse '",
        "Parser error: Error while parsing value '",
    ]
    .iter()
    .find_map(|prefix| message.strip_prefix(prefix))?;
    rest.split_once("' as ").map(|(value, _)| value)
}

pub(super) fn also_failing(message: &str, schema: &Schema, column: &str) -> Vec<String> {
    let mut failing = failing_cells(message, schema, column);
    failing.sort_by_key(|(_, f, _)| strictness_rank(f.data_type()));
    failing
        .into_iter()
        .map(|(_, f, _)| f.name().clone())
        .collect()
}

pub(super) fn failing_cells<'a>(
    message: &'a str,
    schema: &'a Schema,
    column: &str,
) -> Vec<(usize, &'a Field, &'a str)> {
    let Some(values) = row_values(message, schema.fields().len()) else {
        return Vec::new();
    };
    schema
        .fields()
        .iter()
        .zip(values)
        .enumerate()
        .filter(|(_, (f, value))| f.name() != column && rejects(f.data_type(), value))
        .map(|(at, (f, value))| (at, f.as_ref(), value))
        .collect()
}

pub(super) fn row_values(message: &str, width: usize) -> Option<Vec<&str>> {
    let after = &message[value_column(message)?..];
    let digits = after.bytes().take_while(u8::is_ascii_digit).count();
    let tail = after[digits..].strip_prefix(" at line ")?;
    let line_digits = tail.bytes().take_while(u8::is_ascii_digit).count();
    let row = tail[line_digits..]
        .strip_prefix(". Row data: '[")?
        .strip_suffix("]'")?;
    let values: Vec<&str> = row.split(',').collect();
    (values.len() == width).then_some(values)
}

pub(super) fn shift_line(message: &str, by: usize) -> String {
    let from = value_column(message).unwrap_or(0);
    for (i, marker) in message[from..].match_indices(" line ") {
        let at = from + i + marker.len();
        let digits = message[at..].bytes().take_while(u8::is_ascii_digit).count();
        if let Ok(line) = message[at..at + digits].parse::<usize>() {
            return format!("{}{}{}", &message[..at], line + by, &message[at + digits..]);
        }
    }
    message.to_owned()
}

pub(super) fn error_column_index(message: &str) -> Option<usize> {
    let after = &message[value_column(message)?..];
    let digits = after.bytes().take_while(u8::is_ascii_digit).count();
    after[..digits].parse().ok()
}

pub(super) fn parse_error_column(message: &str, names: &[String]) -> Option<String> {
    names.get(error_column_index(message)?).cloned()
}

pub(super) fn value_column(message: &str) -> Option<usize> {
    const TIMESTAMP: &str = "Parser error: Error parsing column ";
    const VALUE: &str = "value '";
    const TYPE: &str = "' as type '";
    const COLUMN: &str = "' for column ";
    if message.starts_with(TIMESTAMP) {
        return Some(TIMESTAMP.len());
    }
    let value_at = message.find(VALUE)? + VALUE.len();
    message
        .match_indices(TYPE)
        .filter_map(|(at, _)| {
            let after_type = at + TYPE.len();
            let column_at = after_type + message[after_type..].find(COLUMN)? + COLUMN.len();
            let digits = message[column_at..]
                .bytes()
                .take_while(u8::is_ascii_digit)
                .count();
            let tail = message[column_at + digits..].strip_prefix(" at line ")?;
            let line_digits = tail.bytes().take_while(u8::is_ascii_digit).count();
            let row = tail[line_digits..].strip_prefix(". Row data: '")?;
            row.contains(&message[value_at..at]).then_some(column_at)
        })
        .last()
}
