use std::path::Path;
use std::sync::Arc;

use arrow::array::{ArrayRef, RecordBatch, StringBuilder};
use arrow::datatypes::{DataType, Field, Schema};

use super::dimensions::group_digits;
use super::sqlite::resolve_table;
use super::BatchSource;
use crate::cancel::ConversionCancellation;
use crate::detail::Detail;
use crate::format::{Sheet, SheetKind, SheetSelector};
use crate::inspect::bounded_names;
use crate::note::{Note, NoteDetail, NoteKind};
use crate::rich_content::{read_html_tables, HtmlReadError, HtmlTable, HtmlTables};
use crate::{InputFormat, IqlebError};

pub(crate) const MEMORY_FACTOR: u64 = 16;
const MAX_TABLES: usize = 500_000;
const MAX_COLUMNS: usize = 2_048;

fn refused(path: &Path, message: impl ToString) -> IqlebError {
    IqlebError::ReadFailed {
        path: path.display().to_string(),
        detail: Detail::html_tables_refused(message),
    }
}

fn names(count: usize) -> Vec<String> {
    (1..=count.min(MAX_TABLES))
        .map(|at| format!("table-{at}"))
        .collect()
}

pub(crate) fn memory_refusal(path: &Path, length: u64, share: u64) -> Option<IqlebError> {
    (length.saturating_mul(MEMORY_FACTOR) > share).then(|| IqlebError::NeedsMemory {
        path: path.display().to_string(),
        detail: Detail::html_tables_refused(format!(
            "reading its tables takes about {MEMORY_FACTOR} times the file ({}), above the {} this conversion may use",
            super::guard::human_bytes(length.saturating_mul(MEMORY_FACTOR)),
            super::guard::human_bytes(share)
        )),
    })
}

fn load(path: &Path, cancellation: &ConversionCancellation) -> Result<HtmlTables, IqlebError> {
    let length = std::fs::metadata(path)
        .map_err(|source| IqlebError::Io {
            path: path.display().to_string(),
            source,
        })?
        .len();
    let share = crate::convert::resources::memory_share() as u64;
    if let Some(refusal) = memory_refusal(path, length, share) {
        return Err(refusal);
    }
    let bytes = std::fs::read(path).map_err(|source| IqlebError::Io {
        path: path.display().to_string(),
        source,
    })?;
    read_html_tables(&bytes, &|| cancellation.is_cancelled()).map_err(|error| match error {
        HtmlReadError::Cancelled => crate::cancel::cancelled(path, "reading HTML tables"),
        other => refused(path, other),
    })
}

pub(crate) fn table_names(path: &Path) -> Result<Vec<Sheet>, IqlebError> {
    let found = load(path, &ConversionCancellation::new())?;
    Ok(names(found.tables.len())
        .into_iter()
        .map(|name| Sheet {
            name,
            kind: SheetKind::Worksheet,
            hidden: false,
        })
        .collect())
}

fn choose(
    path: &Path,
    count: usize,
    selector: Option<&SheetSelector>,
) -> Result<usize, IqlebError> {
    if count == 0 {
        return Err(refused(path, "it has no <table> element to read"));
    }
    let names = names(count);
    let chosen = resolve_table(&names, selector).map_err(|error| match error {
        IqlebError::TableNotFound { name, .. } => {
            let held = match count {
                1..=3 => names.join(", "),
                _ => format!("table-1 to table-{count}"),
            };
            refused(path, format!("it has no table '{name}'. It holds: {held}"))
        }
        IqlebError::TableIndexOutOfRange { index, count } => refused(
            path,
            format!("table index {index} is out of range; it holds {count}"),
        ),
        other => other,
    })?;
    Ok(names.iter().position(|name| *name == chosen).unwrap_or(0))
}

pub(crate) fn resolve(path: &Path, selector: Option<&SheetSelector>) -> Result<String, IqlebError> {
    let found = load(path, &ConversionCancellation::new())?;
    let at = choose(path, found.tables.len(), selector)?;
    Ok(names(found.tables.len()).swap_remove(at))
}

fn unique_names(header: Vec<String>) -> (Vec<String>, u64, u64) {
    let mut next_copy = std::collections::HashMap::new();
    let mut blank = 0;
    let mut renamed = 0;
    let named = header
        .into_iter()
        .enumerate()
        .map(|(at, raw)| {
            let mut name = if raw.is_empty() {
                blank += 1;
                format!("column_{}", at + 1)
            } else {
                raw
            };
            if let Some(mut copy) = next_copy.remove(&name) {
                renamed += 1;
                let base = name;
                name = format!("{base}_{copy}");
                while next_copy.contains_key(&name) {
                    copy += 1;
                    name = format!("{base}_{copy}");
                }
                next_copy.insert(base, copy + 1);
            }
            next_copy.insert(name.clone(), 2);
            name
        })
        .collect();
    (named, blank, renamed)
}

struct Batches {
    rows: std::vec::IntoIter<Vec<Arc<str>>>,
    schema: Arc<Schema>,
}

impl Iterator for Batches {
    type Item = Result<RecordBatch, IqlebError>;

    fn next(&mut self) -> Option<Self::Item> {
        let width = self.schema.fields().len();
        let mut builders: Vec<StringBuilder> = (0..width.min(MAX_COLUMNS))
            .map(|_| StringBuilder::new())
            .collect();
        let mut count = 0;
        while count < super::BATCH_SIZE {
            let Some(row) = self.rows.next() else { break };
            for (builder, value) in builders.iter_mut().zip(row) {
                builder.append_value(value);
            }
            count += 1;
        }
        if count == 0 {
            return None;
        }
        let arrays: Vec<ArrayRef> = builders
            .into_iter()
            .map(|mut builder| Arc::new(builder.finish()) as ArrayRef)
            .collect();
        Some(
            RecordBatch::try_new(self.schema.clone(), arrays)
                .map_err(|error| IqlebError::read(Path::new(""), error)),
        )
    }
}

pub(crate) fn open(
    path: &Path,
    selector: Option<&SheetSelector>,
    cancellation: &ConversionCancellation,
) -> Result<BatchSource, IqlebError> {
    let found = load(path, cancellation)?;
    let at = choose(path, found.tables.len(), selector)?;
    let name = names(found.tables.len()).swap_remove(at);
    let left_out = selector.map_or(found.tables.len() - 1, |_| 0);
    let HtmlTable {
        header,
        rows,
        expanded,
        nested,
        equations,
        captions,
    } = found.tables.into_iter().nth(at).expect("chosen in range");
    if header.is_empty() {
        return Err(refused(path, format!("'{name}' has no cells to read")));
    }
    let (columns, blank, renamed) = unique_names(header);
    let schema = Arc::new(Schema::new(
        columns
            .iter()
            .map(|column| Field::new(column, DataType::Utf8, true))
            .collect::<Vec<_>>(),
    ));
    crate::types::check_duplicate_fields(schema.fields(), InputFormat::HtmlTables)?;
    let note = report(
        &name,
        rows.len() as u64,
        columns.len(),
        [
            (
                expanded,
                "cells repeat the text of a cell with colspan or rowspan",
            ),
            (nested, "nested tables kept as text inside their cell"),
            (equations as u64, "equations read as linear text"),
            (blank, "columns without a header are named column_N"),
            (renamed, "repeated header names got a numeric suffix"),
        ],
        &captions,
    );
    let total = rows.len() as u64;
    Ok(BatchSource {
        schema: schema.clone(),
        total_rows: Some(total),
        bytes_read: None,
        batches: Box::new(Batches {
            rows: rows.into_iter(),
            schema,
        }),
        note: Note::combine(
            [note]
                .into_iter()
                .chain(Note::sheet_chosen(&name, left_out, "table"))
                .collect(),
        ),
        metadata_stats: None,
    })
}

fn report(
    name: &str,
    rows: u64,
    columns: usize,
    counts: [(u64, &str); 5],
    captions: &[String],
) -> Note {
    let mut text = format!(
        "HTML tables: '{name}' read as {} rows with {} columns",
        group_digits(rows),
        group_digits(columns as u64)
    );
    for (count, what) in counts {
        if count > 0 {
            text.push_str(&format!("; {} {what}", group_digits(count)));
        }
    }
    if !captions.is_empty() {
        text.push_str(&format!(
            "; not in the output: the table caption '{}'",
            bounded_names(captions.iter().map(String::as_str))
        ));
    }
    Note::new(
        text,
        NoteDetail {
            count: Some(counts[0].0),
            ..NoteDetail::new(NoteKind::StatisticalFileReport)
        },
    )
}

#[cfg(test)]
mod tests;
