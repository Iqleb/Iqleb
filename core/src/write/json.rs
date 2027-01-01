mod cells;
mod rows;
mod sharing;

use arrow::array::RecordBatch;
use arrow::datatypes::Schema;
use serde_json::Value;
use std::io::Write;
use std::path::Path;

use rows::{Layout, Target};
use sharing::{extra_jobs, write_batches, write_pieces};

use super::{text, Destination};
use crate::format::Compression;
use crate::nested::non_finite;
use crate::note::{listed, quoted};
use crate::progress::{Progress, ProgressThrottle};
use crate::read::json::{MAX_JSON_SCHEMA_BYTES, MAX_JSON_SCHEMA_FIELDS};
use crate::read::BatchSource;
use crate::{IqlebError, Note, NoteDetail, NoteKind};

pub(crate) fn check_columns(schema: &Schema) -> Result<(), IqlebError> {
    check_column_count(schema.fields().len())?;
    let size: usize = schema.fields().iter().map(|f| f.name().len()).sum();
    if size > MAX_JSON_SCHEMA_BYTES {
        return Err(IqlebError::JsonSchemaLimit { size: size as u64 });
    }
    Ok(())
}

pub(crate) fn check_column_count(columns: usize) -> Result<(), IqlebError> {
    if columns > MAX_JSON_SCHEMA_FIELDS {
        return Err(IqlebError::JsonFieldLimit {
            columns: columns as u64,
        });
    }
    Ok(())
}

pub(super) fn tally(batch: &RecordBatch, counts: &mut [u64]) {
    for (count, array) in counts.iter_mut().zip(batch.columns()) {
        *count += non_finite::cells(array.as_ref());
    }
}

const NON_FINITE_REASON: &str =
    "JSON has no number for them, so a reader sees those columns as text";

pub(super) fn non_finite_note(schema: &Schema, counts: Vec<u64>, reason: &str) -> Option<Note> {
    let affected: Vec<(String, u64)> = schema
        .fields()
        .iter()
        .zip(counts)
        .filter(|(_, count)| *count > 0)
        .map(|(field, count)| (field.name().clone(), count))
        .collect();
    non_finite::note(affected, "", reason)
}

pub(super) fn empty_table_note(schema: &Schema, label: &str) -> Option<Note> {
    if schema.fields().is_empty() {
        return None;
    }
    let names: Vec<String> = schema.fields().iter().map(|f| f.name().clone()).collect();
    let listed = listed(names.iter().map(|name| quoted(name)), ", ");
    Some(Note::new(
        format!(
            "The table has no rows, so the {label} file does not store its column names or \
             types ({listed}) and Iqleb cannot read it back — write CSV, TSV, Parquet, Arrow or \
             XLSX to keep the columns."
        ),
        NoteDetail {
            columns: names,
            ..NoteDetail::new(NoteKind::EmptyTableColumnsNotStored)
        },
    ))
}

pub(crate) fn cell_to_json(
    batch: &RecordBatch,
    col: usize,
    row: usize,
    input: &Path,
) -> Result<Value, IqlebError> {
    crate::nested::array_value_to_json(
        batch.column(col).as_ref(),
        row,
        input,
        batch.schema_ref().field(col).name(),
    )
}

const ARRAY: Layout = Layout {
    before_first: b"\n  ",
    before: b",\n  ",
    after: b"",
};

const LINES: Layout = Layout {
    before_first: b"",
    before: b"",
    after: b"\n",
};

fn write_rows<W: Write + ?Sized, F: FnMut(Progress)>(
    source: BatchSource,
    out: &mut W,
    (input, display): (&Path, &Path),
    layout: &Layout,
    progress: &mut ProgressThrottle<F>,
) -> Result<(u64, Vec<u64>), IqlebError> {
    let schema = source.schema;
    let mut counts = vec![0u64; schema.fields().len()];
    let target = Target {
        input,
        display,
        layout,
    };
    let batches = source
        .batches
        .inspect(|batch| batch.iter().for_each(|batch| tally(batch, &mut counts)));
    let mut progress = |rows| progress.add(rows);
    let written = if Compression::from_path(display) == Compression::Gzip {
        let mut written = 0;
        for batch in batches {
            let batch = batch?;
            write_pieces(&batch, out, target, written)?;
            written += batch.num_rows() as u64;
            progress(batch.num_rows() as u64);
        }
        written
    } else {
        write_batches(batches, out, target, extra_jobs, &mut progress)?
    };
    Ok((written, counts))
}

pub(crate) fn write_array<F: FnMut(Progress)>(
    source: BatchSource,
    input: &Path,
    dest: Destination<'_>,
    progress: &mut ProgressThrottle<F>,
) -> Result<Option<Note>, IqlebError> {
    let mut note = None;
    text::write(dest, |out| {
        note = write_array_to(source, out, input, dest.display, progress)?;
        Ok(())
    })?;
    Ok(note)
}

pub(crate) fn write_array_to<W: Write + ?Sized, F: FnMut(Progress)>(
    source: BatchSource,
    out: &mut W,
    input: &Path,
    display: &Path,
    progress: &mut ProgressThrottle<F>,
) -> Result<Option<Note>, IqlebError> {
    let schema = source.schema.clone();
    out.write_all(b"[")
        .map_err(|e| IqlebError::write_foreign(display, e))?;
    let (rows, counts) = write_rows(source, out, (input, display), &ARRAY, progress)?;
    let close: &[u8] = if rows == 0 { b"]\n" } else { b"\n]\n" };
    out.write_all(close)
        .map_err(|e| IqlebError::write_foreign(display, e))?;
    Ok(if rows == 0 {
        empty_table_note(&schema, "JSON")
    } else {
        non_finite_note(&schema, counts, NON_FINITE_REASON)
    })
}

pub(crate) fn write_lines<F: FnMut(Progress)>(
    source: BatchSource,
    input: &Path,
    dest: Destination<'_>,
    progress: &mut ProgressThrottle<F>,
) -> Result<Option<Note>, IqlebError> {
    let mut note = None;
    text::write(dest, |out| {
        note = write_lines_to(source, out, input, dest.display, progress)?;
        Ok(())
    })?;
    Ok(note)
}

pub(crate) fn write_lines_to<W: Write + ?Sized, F: FnMut(Progress)>(
    source: BatchSource,
    out: &mut W,
    input: &Path,
    display: &Path,
    progress: &mut ProgressThrottle<F>,
) -> Result<Option<Note>, IqlebError> {
    let schema = source.schema.clone();
    let (rows, counts) = write_rows(source, out, (input, display), &LINES, progress)?;
    Ok(if rows == 0 {
        empty_table_note(&schema, "JSONL")
    } else {
        non_finite_note(&schema, counts, NON_FINITE_REASON)
    })
}

#[cfg(test)]
mod tests;
