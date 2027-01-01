use arrow::array::RecordBatch;
use arrow::datatypes::SchemaRef;
use std::io::BufReader;
use std::path::Path;

use super::super::encoding::text_io_error;
use super::super::guard::Budget;
use super::super::json::tree::Record;
use super::super::json::{
    find_late_key, late_key_error, record_too_large, JsonBatcher, NestedLedger,
    MAX_JSON_BATCH_BYTES, MAX_JSON_RECORD_BYTES,
};
use super::super::text_parallel;
use super::{is_blank_line, next_bounded_line, parse_line, BoundedLine};
use crate::types::UiType;
use crate::{IqlebError, Position};

const MAX_PREALLOCATED_ROWS: usize = 64 * 1024;

pub(super) fn decode_manual_range(
    path: &Path,
    schema: &SchemaRef,
    names: &[String],
    ui_types: &[UiType],
    budget: &Budget,
    (_, _, lines_before): (u64, u64, usize),
    reader: text_parallel::RangeReader,
) -> Vec<Result<RecordBatch, IqlebError>> {
    let mut bounded = BufReader::new(reader);

    let mut batcher = JsonBatcher::new(schema.clone(), names.to_vec(), ui_types.to_vec());
    let mut ledger = NestedLedger::new(budget.clone()).bounded_to(schema);
    let mut out = text_parallel::ChunkBuffer::new();
    let batch_rows = text_parallel::decode_batch_rows(schema);
    let mut records: Vec<Record> = Vec::with_capacity(batch_rows.min(MAX_PREALLOCATED_ROWS));
    let mut line_numbers: Vec<usize> = Vec::with_capacity(batch_rows.min(MAX_PREALLOCATED_ROWS));
    let mut batch_bytes = 0usize;
    let mut line_no = lines_before;
    let mut buf: Vec<u8> = Vec::new();
    loop {
        let (line, unterminated) =
            match next_bounded_line(&mut bounded, MAX_JSON_RECORD_BYTES, &mut buf) {
                Ok(BoundedLine::Eof) => break,
                Ok(BoundedLine::TooLong) => {
                    out.push(
                        path,
                        Err(record_too_large(path, Position::Line(line_no + 1))),
                    );
                    return out.finish();
                }
                Ok(BoundedLine::Line(line)) => (line, false),
                Ok(BoundedLine::Unterminated(line)) => (line, true),
                Err(e) => {
                    out.push(path, Err(text_io_error(path, false, e)));
                    return out.finish();
                }
            };
        let this_line_no = line_no;
        line_no += 1;
        if is_blank_line(line) {
            continue;
        }
        let bytes = line.len();
        match parse_line(path, this_line_no, line, unterminated, &mut ledger) {
            Ok(rec) => match find_late_key(&rec, schema.fields()) {
                Some(key) => {
                    out.push(
                        path,
                        Err(late_key_error(&key, Some(Position::Line(this_line_no + 1)))),
                    );
                    return out.finish();
                }
                None => {
                    batch_bytes += bytes;
                    records.push(rec);
                    line_numbers.push(this_line_no + 1);
                }
            },
            Err(e) => {
                out.push(path, Err(e));
                return out.finish();
            }
        }
        if records.len() >= batch_rows || batch_bytes >= MAX_JSON_BATCH_BYTES {
            let built = batcher.build(
                path,
                std::mem::take(&mut records),
                |i| Position::Line(line_numbers[i]),
                &ledger,
            );
            ledger.release();
            if !out.push(path, built) {
                return out.finish();
            }
            line_numbers.clear();
            batch_bytes = 0;
        }
    }
    if !records.is_empty() {
        out.push(
            path,
            batcher.build(path, records, |i| Position::Line(line_numbers[i]), &ledger),
        );
    }
    out.finish()
}
