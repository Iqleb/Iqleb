mod bson;
mod cbor;
mod cell;
mod msgpack;

use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::Path;

use arrow::array::RecordBatch;

use self::cell::Column;
use super::json::{empty_table_note, non_finite_note, tally};
use super::Destination;
use crate::format::OutputFormat;
use crate::progress::{Progress, ProgressThrottle};
use crate::read::json::MAX_JSON_RECORD_BYTES;
use crate::read::BatchSource;
use crate::types::check_duplicate_columns;
use crate::{IqlebError, Note};

const ARRAY32: u8 = 0xdd;
const CBOR_OPEN_ARRAY: u8 = 0x9f;
const CBOR_BREAK: u8 = 0xff;

pub(crate) fn write<F: FnMut(Progress)>(
    to: OutputFormat,
    source: BatchSource,
    input: &Path,
    dest: Destination<'_>,
    progress: &mut ProgressThrottle<F>,
) -> Result<Option<Note>, IqlebError> {
    let schema = source.schema.clone();
    check_duplicate_columns(schema.fields().iter().map(|field| field.name().as_str()))?;
    let columns: Vec<Column> = schema.fields().iter().map(|f| Column::of(f)).collect();
    let names: Vec<String> = schema.fields().iter().map(|f| f.name().clone()).collect();
    let fail = |error: std::io::Error| IqlebError::write_foreign(dest.display, error);
    let file = crate::claim::create_staged(dest.path)
        .map_err(|e| IqlebError::write_error(dest.display, e))?;
    let mut out = BufWriter::new(file);
    match to {
        OutputFormat::Msgpack => out.write_all(&[ARRAY32, 0, 0, 0, 0]),
        OutputFormat::Cbor => out.write_all(&[CBOR_OPEN_ARRAY]),
        _ => Ok(()),
    }
    .map_err(fail)?;

    let label = match to {
        OutputFormat::Msgpack => "MessagePack",
        OutputFormat::Bson => "BSON",
        _ => "CBOR",
    };
    let mut counts: Vec<u64> = names.iter().map(|_| 0).collect();
    let mut truncated = counts.clone();
    let mut rows = 0u64;
    let mut record = Vec::new();
    for batch in source.batches {
        let batch: RecordBatch = batch?;
        tally(&batch, &mut counts);
        let mut cells = Vec::new();
        for row in 0..batch.num_rows() {
            cells.clear();
            for (col, column) in columns.iter().enumerate() {
                cells.push(column.cell(&batch, col, row, input)?);
            }
            rows += 1;
            if to == OutputFormat::Bson {
                for (count, cell) in truncated.iter_mut().zip(&cells) {
                    *count += u64::from(bson::truncates(cell));
                }
            }
            record.clear();
            match to {
                OutputFormat::Msgpack => msgpack::record(&mut record, &names, &cells),
                OutputFormat::Bson => bson::record(&mut record, &names, &cells),
                _ => cbor::record(&mut record, &names, &cells),
            }
            .map_err(|message| IqlebError::write_output_refused(dest.display, &message))?;
            if record.len() > MAX_JSON_RECORD_BYTES {
                return Err(IqlebError::JsonRecordLimit {
                    row: rows,
                    size: record.len() as u64,
                });
            }
            out.write_all(&record).map_err(fail)?;
        }
        progress.add(batch.num_rows() as u64);
    }
    if to == OutputFormat::Cbor {
        out.write_all(&[CBOR_BREAK]).map_err(fail)?;
    }
    if to == OutputFormat::Msgpack {
        let count = msgpack_array_length(rows, dest.display)?;
        out.flush().map_err(fail)?;
        let file = out.get_mut();
        file.seek(SeekFrom::Start(1)).map_err(fail)?;
        file.write_all(&count.to_be_bytes()).map_err(fail)?;
    }
    out.flush().map_err(fail)?;
    Ok(if rows == 0 {
        empty_table_note(&schema, label)
    } else {
        Note::combine(
            [
                non_finite_note(&schema, counts, "a reader sees those columns as text"),
                bson::truncation_note(&names, truncated),
            ]
            .into_iter()
            .flatten()
            .collect(),
        )
    })
}

pub(crate) fn msgpack_array_length(rows: u64, display: &Path) -> Result<u32, IqlebError> {
    u32::try_from(rows).map_err(|_| {
        IqlebError::write_output_refused(
            display,
            "a MessagePack array holds at most 2^32 - 1 records",
        )
    })
}
