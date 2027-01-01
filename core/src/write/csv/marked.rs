use arrow::array::{ArrayRef, AsArray, RecordBatch, StringArray};
use arrow::datatypes::Schema;
use std::collections::HashSet;
use std::sync::Arc;

use crate::read::csv::padded_number;

const MAX_PREALLOCATED_BYTES: usize = 1 << 20;

const MARKER: char = '\u{FDD0}';
const INDEX_DIGITS: [char; 10] = [
    '\u{FDD1}', '\u{FDD2}', '\u{FDD3}', '\u{FDD4}', '\u{FDD5}', '\u{FDD6}', '\u{FDD7}', '\u{FDD8}',
    '\u{FDD9}', '\u{FDDA}',
];

#[cfg(test)]
thread_local! {
    pub(super) static STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

const ID_DIGITS: [char; 16] = [
    '\u{FDE0}', '\u{FDE1}', '\u{FDE2}', '\u{FDE3}', '\u{FDE4}', '\u{FDE5}', '\u{FDE6}', '\u{FDE7}',
    '\u{FDE8}', '\u{FDE9}', '\u{FDEA}', '\u{FDEB}', '\u{FDEC}', '\u{FDED}', '\u{FDEE}', '\u{FDEF}',
];

fn marker_of(mut number: usize) -> String {
    let mut marker = MARKER.to_string();
    loop {
        marker.push(ID_DIGITS[number % ID_DIGITS.len()]);
        number /= ID_DIGITS.len();
        if number == 0 {
            break;
        }
    }
    marker.push(MARKER);
    marker
}

fn unused_marker<'a>(values: impl Iterator<Item = &'a str>) -> String {
    let mut taken = HashSet::new();
    for value in values {
        #[cfg(test)]
        STEPS.with(|steps| steps.set(steps.get() + value.len()));
        for (start, _) in value.match_indices(MARKER) {
            let id = &value[start + MARKER.len_utf8()..];
            let end = id.find(|c| !ID_DIGITS.contains(&c)).unwrap_or(id.len());
            if end > 0 && id[end..].starts_with(MARKER) {
                taken.insert(&value[start..start + 2 * MARKER.len_utf8() + end]);
            }
        }
    }
    let mut number = 0;
    loop {
        let marker = marker_of(number);
        if !taken.contains(marker.as_str()) {
            return marker;
        }
        number += 1;
    }
}

pub(super) struct MarkedBatch {
    pub(super) batch: RecordBatch,
    marker: String,
    cells: Vec<String>,
}

impl MarkedBatch {
    pub(super) fn new(batch: &RecordBatch, quoted: &[u8]) -> Option<Self> {
        let texts = || {
            batch
                .columns()
                .iter()
                .filter_map(|c| c.as_string_opt::<i32>())
        };
        let mut table = [false; 256];
        for &byte in quoted {
            table[usize::from(byte)] = true;
        }
        let hits = |value: &str| value.bytes().any(|b| table[usize::from(b)]);
        let schema = batch.schema();
        let sniffed = !quoted.is_empty()
            && (texts().any(|t| t.value_data().iter().any(|&b| table[usize::from(b)]))
                || schema.fields().iter().any(|f| hits(f.name())));
        if !sniffed && !texts().any(|t| t.iter().flatten().any(padded_number)) {
            return None;
        }
        let marker = unused_marker(
            texts()
                .flat_map(|t| t.iter().flatten())
                .chain(schema.fields().iter().map(|f| f.name().as_str())),
        );
        let mut cells = Vec::new();
        let mut mark = |value: &str| {
            cells.push(value.to_string());
            let index: String = (cells.len() - 1)
                .to_string()
                .bytes()
                .map(|digit| INDEX_DIGITS[usize::from(digit - b'0')])
                .collect();
            format!("{marker}{index}{marker}")
        };
        let fields: Vec<_> = schema
            .fields()
            .iter()
            .map(|f| {
                if sniffed && hits(f.name()) {
                    Arc::new(f.as_ref().clone().with_name(mark(f.name())))
                } else {
                    f.clone()
                }
            })
            .collect();
        let columns = batch
            .columns()
            .iter()
            .map(|column| match column.as_string_opt::<i32>() {
                Some(text) => Arc::new(
                    text.iter()
                        .map(|cell| {
                            cell.map(|value| {
                                if padded_number(value) || (sniffed && hits(value)) {
                                    mark(value)
                                } else {
                                    value.to_string()
                                }
                            })
                        })
                        .collect::<StringArray>(),
                ) as ArrayRef,
                None => column.clone(),
            })
            .collect();
        let batch = RecordBatch::try_new(Arc::new(Schema::new(fields)), columns).ok()?;
        Some(Self {
            batch,
            marker,
            cells,
        })
    }

    pub(super) fn restore(&self, written: &[u8]) -> Vec<u8> {
        let marker = self.marker.as_bytes();
        let find = |bytes: &[u8]| bytes.windows(marker.len()).position(|w| w == marker);
        let mut out = Vec::with_capacity(written.len().min(MAX_PREALLOCATED_BYTES));
        let mut rest = written;
        while let Some(start) = find(rest) {
            out.extend_from_slice(&rest[..start]);
            rest = &rest[start + marker.len()..];
            let end = find(rest).expect("a marked cell closes with its marker");
            let index = std::str::from_utf8(&rest[..end])
                .expect("a marked cell holds its index")
                .chars()
                .fold(0, |index, digit| {
                    index * 10
                        + INDEX_DIGITS
                            .iter()
                            .position(|&d| d == digit)
                            .expect("a marked cell holds index digits")
                });
            out.push(b'"');
            for &byte in self.cells[index].as_bytes() {
                if byte == b'"' {
                    out.push(b'"');
                }
                out.push(byte);
            }
            out.push(b'"');
            rest = &rest[end + marker.len()..];
        }
        out.extend_from_slice(rest);
        out
    }
}
