// JSON Lines reader.

mod arrow_stream;
mod bounded_line;
mod discovery;
mod element_charge;
mod flat_stream;
mod manual_range;
mod record;
mod surrogate_pairs;

use arrow_stream::{decode_flat_range, decode_json_stream, read_error};
use bounded_line::{next_bounded_line, BoundedLine};
use discovery::{discover, sample_schema};
use flat_stream::FlatLines;
use manual_range::decode_manual_range;
use record::{is_blank_line, parse_line};

use std::path::Path;

use super::encoding::text_io_error;
use super::guard::Budget;
use super::json::tree::Record;
use super::json::{
    find_late_key, late_key_error, record_too_large, FlatSchema, JsonBatcher, NestedLedger,
    MAX_JSON_BATCH_BYTES, MAX_JSON_RECORD_BYTES,
};
use super::{
    open_after_bom, open_after_bom_counted, text_parallel, BatchSource, SchemaScope, TextInput,
    BATCH_SIZE,
};
use crate::cancel::ConversionCancellation;
use crate::{Detail, IqlebError, Position};

pub(crate) fn open(
    path: &Path,
    force_string: &[String],
    scope: SchemaScope,
    cancellation: &ConversionCancellation,
) -> Result<BatchSource, IqlebError> {
    let stamp = text_parallel::stamp(path)?;
    let budget = Budget::for_conversion(path);
    let (cols, complete, sample_bytes, sample_lines) = match scope {
        SchemaScope::Complete(progress) => (
            discover(path, progress, cancellation, &budget)?,
            true,
            u64::MAX,
            usize::MAX,
        ),
        SchemaScope::Sample => {
            let (cols, bytes, lines) = sample_schema(path, &budget)?;
            (cols, false, bytes, lines)
        }
    };
    if cols.names.is_empty() {
        return Err(IqlebError::EmptyInput {
            path: path.display().to_string(),
            detail: Detail::None,
        });
    }

    let ui_types = cols.ui_types_forcing(force_string);
    let schema = cols.schema_with(&ui_types);
    let note = crate::Note::combine(
        cols.text_fallback_note()
            .into_iter()
            .chain(cols.sparse_note())
            .collect(),
    );
    let chunk_plan = if complete {
        text_parallel::plan_capped(
            path,
            false,
            None,
            0,
            text_parallel::json_chunk_records(&schema),
        )
        .map_err(|e| IqlebError::io(path, e))?
    } else {
        None
    };
    text_parallel::ensure_unchanged(path, &stamp)?;

    if cols.needs_value_stringify(&ui_types) {
        let names = cols.names;

        if let Some(chunk_plan) = chunk_plan {
            let path_owned = path.to_path_buf();
            let names_for_chunks = names.clone();
            let ui_types_for_chunks = ui_types.clone();
            let schema_for_chunks = schema.clone();
            let budget_for_chunks = budget.clone();
            let (batches, bytes_read) =
                text_parallel::run_chunks(chunk_plan, move |range, reader| {
                    decode_manual_range(
                        &path_owned,
                        &schema_for_chunks,
                        &names_for_chunks,
                        &ui_types_for_chunks,
                        &budget_for_chunks,
                        range,
                        reader,
                    )
                });
            return Ok(BatchSource::streamed(schema, note, batches, bytes_read));
        }

        let path_owned = path.to_path_buf();
        let (TextInput { mut reader, trip }, bytes_read) = super::open_after_bom_counted(path)?;
        let schema_for_iter = schema.clone();
        let mut done = false;
        let mut line_no = 0usize;
        let mut buf: Vec<u8> = Vec::new();
        let mut batcher = JsonBatcher::new(schema.clone(), names, ui_types);
        let mut ledger = NestedLedger::new(budget.clone()).bounded_to(&schema);

        let batches = std::iter::from_fn(move || {
            if done {
                return None;
            }
            let mut records: Vec<Record> = Vec::with_capacity(BATCH_SIZE);
            let mut line_numbers: Vec<usize> = Vec::with_capacity(BATCH_SIZE);
            let mut batch_bytes = 0usize;
            while records.len() < BATCH_SIZE && batch_bytes < MAX_JSON_BATCH_BYTES {
                if line_no == sample_lines && !records.is_empty() {
                    break;
                }
                let (line, unterminated) =
                    match next_bounded_line(&mut reader, MAX_JSON_RECORD_BYTES, &mut buf) {
                        Ok(BoundedLine::Eof) => {
                            done = true;
                            break;
                        }
                        Ok(BoundedLine::TooLong) => {
                            done = true;
                            return Some(Err(record_too_large(
                                &path_owned,
                                Position::Line(line_no + 1),
                            )));
                        }
                        Ok(BoundedLine::Line(line)) => (line, false),
                        Ok(BoundedLine::Unterminated(line)) => (line, true),
                        Err(e) => {
                            done = true;
                            return Some(Err(trip.promote(text_io_error(&path_owned, false, e))));
                        }
                    };
                let this_line_no = line_no;
                line_no += 1;
                if is_blank_line(line) {
                    continue;
                }
                let bytes = line.len();
                match parse_line(&path_owned, this_line_no, line, unterminated, &mut ledger) {
                    Ok(rec) => match find_late_key(&rec, schema_for_iter.fields()) {
                        Some(key) => {
                            done = true;
                            return Some(Err(late_key_error(
                                &key,
                                Some(Position::Line(this_line_no + 1)),
                            )));
                        }
                        None => {
                            batch_bytes += bytes;
                            records.push(rec);
                            line_numbers.push(this_line_no + 1);
                        }
                    },
                    Err(e) => {
                        done = true;
                        return Some(Err(e));
                    }
                }
            }
            if records.is_empty() {
                return None;
            }
            let line_numbers_for_label = line_numbers.clone();
            let built = batcher.build(
                &path_owned,
                records,
                move |i| Position::Line(line_numbers_for_label[i]),
                &ledger,
            );
            ledger.release();
            Some(built)
        });

        Ok(BatchSource::streamed(
            schema,
            note,
            Box::new(batches),
            bytes_read,
        ))
    } else {
        let flat_lines = FlatSchema::new(&schema).map(|flat| FlatLines {
            path: path.to_path_buf(),
            flat,
            budget: budget.clone(),
        });
        if let Some(chunk_plan) = chunk_plan {
            let path_owned = path.to_path_buf();
            let schema_for_chunks = schema.clone();
            let budget_for_chunks = budget.clone();
            let (batches, bytes_read) =
                text_parallel::run_chunks(chunk_plan, move |_, reader| match &flat_lines {
                    Some(lines) => lines.decode_range(reader),
                    None => decode_flat_range(
                        &path_owned,
                        &schema_for_chunks,
                        &budget_for_chunks,
                        reader,
                    ),
                });
            return Ok(BatchSource::streamed(schema, note, batches, bytes_read));
        }

        let (input, bytes_read) = super::open_after_bom_counted(path)?;
        if let Some(lines) = flat_lines.filter(|_| complete) {
            return Ok(BatchSource::streamed(
                schema,
                note,
                Box::new(lines.stream(input)),
                bytes_read,
            ));
        }
        let TextInput {
            reader: counted,
            trip,
        } = input;
        let path_owned = path.to_path_buf();
        let path_for_arrow = path_owned.clone();
        let trip_for_arrow = trip.clone();
        let batches = decode_json_stream(
            counted,
            schema.clone(),
            NestedLedger::new(budget.clone()).bounded_to(&schema),
            sample_bytes,
            move |e| trip.promote(text_io_error(&path_owned, false, e)),
            move |e| trip_for_arrow.promote(read_error(&path_for_arrow, e)),
        )?;

        Ok(BatchSource::streamed(
            schema,
            note,
            Box::new(batches),
            bytes_read,
        ))
    }
}

#[cfg(test)]
mod bounded_line_tests;

#[cfg(test)]
mod tests;
