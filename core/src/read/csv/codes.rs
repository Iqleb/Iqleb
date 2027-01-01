use std::io::Read;
use std::path::Path;

use super::super::{open_text, TextInput, INFER_SAMPLE_ROWS};
use super::dialect::{declared_delimiter, delimited, skip_directive};
use super::quotes::record_limit;
use crate::format::{CsvOptions, InputFormat};

#[derive(Clone, Copy, Default)]
struct Shape {
    exponent: bool,
    other: bool,
}

fn digits(text: &[u8]) -> bool {
    !text.is_empty() && text.iter().all(u8::is_ascii_digit)
}

fn exponent_code(text: &[u8]) -> bool {
    text.iter()
        .position(|byte| byte.eq_ignore_ascii_case(&b'e'))
        .is_some_and(|at| digits(&text[..at]) && digits(&text[at + 1..]))
}

pub(crate) fn code_columns(path: &Path, format: InputFormat, csv: &CsvOptions) -> Vec<String> {
    if csv.all_strings || csv.fixed_widths.is_some() {
        return Vec::new();
    }
    let mut codes = sampled(path, format, csv).unwrap_or_default();
    codes.retain(|name| {
        csv.column_types
            .iter()
            .all(|(declared, _)| declared != name)
    });
    codes
}

fn sampled(path: &Path, format: InputFormat, csv: &CsvOptions) -> Option<Vec<String>> {
    let directive = crate::sniff::sep_directive(path, csv).ok()?;
    let delimiter = declared_delimiter(path, format, csv, directive.as_ref()).ok()?;
    let directive_len = directive.as_ref().map_or(0, |d| d.len);
    let TextInput { reader, .. } = skip_directive(
        open_text(path, delimited(path, csv)).ok()?,
        directive_len,
        path,
    )
    .ok()?;
    let mut records = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(delimiter)
        .quote(csv.quote.unwrap_or(b'"'))
        .escape(csv.escape)
        .comment(csv.comment)
        .from_reader(reader.take(record_limit() as u64));
    let mut record = csv::ByteRecord::new();
    let mut names = Vec::new();
    let mut shapes: Vec<Shape> = Vec::new();
    let mut rows = 0;
    while rows < INFER_SAMPLE_ROWS && records.read_byte_record(&mut record).ok()? {
        if shapes.is_empty() {
            shapes = record.iter().map(|_| Shape::default()).collect();
            if csv.has_header {
                names = record
                    .iter()
                    .enumerate()
                    .map(|(at, name)| column_name(name, at))
                    .collect();
                continue;
            }
            names = record
                .iter()
                .enumerate()
                .map(|(at, _)| format!("column_{}", at + 1))
                .collect();
        }
        rows += 1;
        for (shape, cell) in shapes.iter_mut().zip(&record) {
            let cell = cell.trim_ascii();
            if exponent_code(cell) {
                shape.exponent = true;
            } else if !cell.is_empty() && !digits(cell) {
                shape.other = true;
            }
        }
    }
    Some(
        names
            .into_iter()
            .zip(shapes)
            .filter(|(_, shape)| shape.exponent && !shape.other)
            .map(|(name, _)| name)
            .collect(),
    )
}

fn column_name(name: &[u8], at: usize) -> String {
    let name = String::from_utf8_lossy(name);
    if name.trim().is_empty() {
        format!("column_{}", at + 1)
    } else {
        name.into_owned()
    }
}
