use std::io::Read;
use std::path::Path;

use super::super::{open_text, TextInput};
use super::dialect::{delimited, skip_directive};
use super::line_scan::start_lines_of_records;
use super::quotes::record_limit;
use crate::format::{CsvOptions, InputFormat};
use crate::note::{Note, NoteDetail, NoteKind};
use crate::sniff::CANDIDATES;
use crate::{Detail, IqlebError, Ours};

const TITLE_RECORDS: usize = 50;

struct Widths {
    fields: usize,
    filled: usize,
    numeric: bool,
}

impl Widths {
    fn complete(&self) -> bool {
        self.filled == self.fields
    }
}

fn widths(path: &Path, csv: &CsvOptions, delimiter: u8, directive_len: u64) -> Option<Vec<Widths>> {
    let TextInput { reader, .. } = skip_directive(
        open_text(path, delimited(path, csv)).ok()?,
        directive_len,
        path,
    )
    .ok()?;
    let mut builder = csv::ReaderBuilder::new();
    builder
        .has_headers(false)
        .flexible(true)
        .delimiter(delimiter)
        .quote(csv.quote.unwrap_or(b'"'))
        .escape(csv.escape)
        .comment(csv.comment);
    builder
        .from_reader(reader.take(record_limit() as u64))
        .byte_records()
        .take(TITLE_RECORDS)
        .map(|record| {
            record.ok().map(|record| Widths {
                fields: record.len(),
                filled: record
                    .iter()
                    .filter(|field| !field.trim_ascii().is_empty())
                    .count(),
                numeric: record.iter().any(|field| {
                    std::str::from_utf8(field.trim_ascii())
                        .is_ok_and(|text| text.parse::<f64>().is_ok())
                }),
            })
        })
        .collect()
}

fn title_above(records: &[Widths]) -> Option<usize> {
    let widest = records.iter().map(|r| r.fields).max().filter(|&w| w >= 2)?;
    let header = records.iter().position(|r| r.fields == widest)?;
    let repeated = records.get(header + 1)?.fields == widest;
    let outnumbers = records.iter().filter(|r| r.fields == widest).count() > header;
    (header > 0 && repeated && outnumbers).then_some(header)
}

fn padded_title_above(records: &[Widths]) -> Option<usize> {
    let title = records.first()?;
    let header = records.iter().position(|r| r.filled >= 2)?;
    let repeated = records.get(header + 1)?.filled >= 2;
    let named = records[header].complete() && !records[header].numeric;
    let outnumbers = records.iter().filter(|r| r.filled >= 2).count() > header;
    (title.fields >= 2 && title.filled == 1 && header > 0 && repeated && outnumbers && named)
        .then_some(header)
}

fn file_lines(
    path: &Path,
    format: InputFormat,
    csv: &CsvOptions,
    header: usize,
) -> Option<(usize, usize)> {
    let found = start_lines_of_records(path, format, csv, &[1, header as u64 + 1])?;
    match found[..] {
        [(_, first), (_, line)] => Some((first as usize, line as usize)),
        _ => None,
    }
}

pub(super) fn title_refusal(
    path: &Path,
    format: InputFormat,
    csv: &CsvOptions,
    delimiter: u8,
    directive_len: u64,
) -> Option<IqlebError> {
    if !csv.has_header {
        return None;
    }
    let own = widths(path, csv, delimiter, directive_len)?;
    let guessed = format == InputFormat::Csv
        && csv.delimiter.is_none()
        && directive_len == 0
        && delimiter == b',';
    let other = CANDIDATES
        .into_iter()
        .filter(|&other| guessed && other != delimiter)
        .find_map(|other| {
            let records = widths(path, csv, other, directive_len)?;
            let header = title_above(&records)?;
            let complete = records[header].complete() && records.get(header + 1)?.complete();
            (complete && own.get(header)?.fields == 1).then_some((records, header, other))
        });
    let (records, header, used) = match other {
        Some(found) => found,
        None => {
            let header = title_above(&own)?;
            (own, header, delimiter)
        }
    };
    let used_csv = CsvOptions {
        delimiter: Some(used),
        ..csv.clone()
    };
    let (first_line, line) = file_lines(path, format, &used_csv, header)?;
    Some(IqlebError::ReadFailed {
        path: path.display().to_string(),
        detail: Detail::ours(Ours::CsvTitleAboveHeader {
            line,
            found: records[header].fields,
            first_line,
            first_found: records[0].fields,
            keeps_one_column: used != delimiter,
        }),
    })
}

pub(super) fn padded_title_note(
    path: &Path,
    format: InputFormat,
    csv: &CsvOptions,
    delimiter: u8,
    directive_len: u64,
) -> Option<Note> {
    if !csv.has_header {
        return None;
    }
    let records = widths(path, csv, delimiter, directive_len)?;
    let header = padded_title_above(&records)?;
    let (first_line, line) = file_lines(path, format, csv, header)?;
    Some(Note::new(
        format!(
            "Line {first_line} holds one value followed by empty fields, so it looks like a title, but it was read as the header row. If line {line} is the header row, delete every line above it in a text editor and convert again."
        ),
        NoteDetail {
            count: Some(line as u64),
            ..NoteDetail::new(NoteKind::TitleLineAsHeader)
        },
    ))
}
