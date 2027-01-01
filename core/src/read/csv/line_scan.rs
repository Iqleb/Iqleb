use std::io::{BufRead, BufReader};
use std::path::Path;

use super::super::open_text;
use crate::format::{CsvOptions, InputFormat};

use super::dialect::{delimited, delimiter_for, skip_directive};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum RecordScan {
    Record,
    Comment,
    Field,
    Plain,
    Quoted,
    Escaped,
    Closed,
}

pub(super) fn start_lines_of_records(
    path: &Path,
    format: InputFormat,
    csv: &CsvOptions,
    records: &[u64],
) -> Option<Vec<(u64, u64)>> {
    let mut wanted = records.to_vec();
    wanted.sort_unstable();
    wanted.dedup();
    if wanted.is_empty() {
        return Some(Vec::new());
    }
    let directive = crate::sniff::sep_directive(path, csv).ok()?;
    let delimiter = match (csv.delimiter, &directive) {
        (Some(delimiter), _) => delimiter,
        (None, Some(directive)) => directive.delimiter,
        (None, None) => delimiter_for(path, format, csv).ok()?,
    };
    let directive_len = directive.as_ref().map_or(0, |d| d.len);
    let mut reader = BufReader::new(
        skip_directive(
            open_text(path, delimited(path, csv)).ok()?,
            directive_len,
            path,
        )
        .ok()?
        .reader,
    );
    let quote = csv.quote.unwrap_or(b'"');
    let (mut state, mut line, mut seen, mut after_cr) = (
        RecordScan::Record,
        1 + u64::from(directive_len > 0),
        0,
        false,
    );
    let mut found = Vec::new();
    loop {
        let chunk = reader.fill_buf().ok()?;
        if chunk.is_empty() {
            return Some(found);
        }
        let consumed = chunk.len();
        for &byte in chunk {
            let newline = byte == b'\n' || byte == b'\r';
            if state == RecordScan::Record && !newline && csv.comment != Some(byte) {
                seen += 1;
                if wanted.get(found.len()) == Some(&seen) {
                    found.push((seen, line));
                    if found.len() == wanted.len() {
                        return Some(found);
                    }
                }
                state = RecordScan::Field;
            }
            state = match state {
                RecordScan::Record | RecordScan::Comment if newline => RecordScan::Record,
                RecordScan::Record => RecordScan::Comment,
                RecordScan::Comment => RecordScan::Comment,
                RecordScan::Quoted if byte == quote => RecordScan::Closed,
                RecordScan::Quoted if csv.escape == Some(byte) => RecordScan::Escaped,
                RecordScan::Quoted | RecordScan::Escaped => RecordScan::Quoted,
                _ if newline => RecordScan::Record,
                _ if byte == delimiter => RecordScan::Field,
                RecordScan::Field if byte == quote => RecordScan::Quoted,
                RecordScan::Closed if byte == quote => RecordScan::Quoted,
                _ => RecordScan::Plain,
            };
            line += u64::from(byte == b'\r' || (byte == b'\n' && !after_cr));
            after_cr = byte == b'\r';
        }
        reader.consume(consumed);
    }
}
