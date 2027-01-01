use arrow::array::RecordBatch;
use arrow::datatypes::SchemaRef;
use std::io::{BufRead, BufReader};
use std::path::Path;

use super::super::csv::BATCH_BYTES;
use super::super::encoding::text_io_error;
use super::super::guard::Budget;
use super::super::json::late_key_error;
use super::super::json::late_key_from_arrow_message;
use super::super::json::NestedLedger;
use super::super::text_parallel;
use super::element_charge::ElementCharge;
use super::surrogate_pairs::SurrogatePairs;
use crate::{Detail, IqlebError};

pub(super) fn decode_flat_range(
    path: &Path,
    schema: &SchemaRef,
    budget: &Budget,
    reader: text_parallel::RangeReader,
) -> Vec<Result<RecordBatch, IqlebError>> {
    let bounded = BufReader::new(reader);
    let path_owned = path.to_path_buf();
    let path_for_arrow = path_owned.clone();
    match decode_json_stream(
        bounded,
        schema.clone(),
        NestedLedger::new(budget.clone()).bounded_to(schema),
        u64::MAX,
        move |e| text_io_error(&path_owned, false, e),
        move |e| read_error(&path_for_arrow, e),
    ) {
        Ok(iter) => text_parallel::collect_chunk(path, iter),
        Err(e) => vec![Err(e)],
    }
}

// arrow_json::Reader (the high-level `.build()` iterator) can spin without making progress once
// a strict-mode struct decode fails; its low-level Decoder does not, so batches are pulled by
// driving one directly and stopping the moment either it or the underlying read errors.
pub(super) fn decode_json_stream<R: BufRead + Send + 'static>(
    reader: R,
    schema: SchemaRef,
    ledger: NestedLedger,
    cut: u64,
    io_err: impl Fn(std::io::Error) -> IqlebError + Send + 'static,
    arrow_err: impl Fn(arrow::error::ArrowError) -> IqlebError + Send + 'static,
) -> Result<impl Iterator<Item = Result<RecordBatch, IqlebError>>, IqlebError> {
    let mut decoder = arrow::json::ReaderBuilder::new(schema.clone())
        .with_batch_size(text_parallel::decode_batch_rows(&schema))
        .with_coerce_primitive(true)
        .with_strict_mode(true)
        .build_decoder()
        .map_err(&arrow_err)?;
    let mut reader = SurrogatePairs::new(reader.take(cut));
    let mut charge = ElementCharge::new(ledger, &schema);
    let mut done = false;
    Ok(std::iter::from_fn(move || {
        if done {
            return None;
        }
        let mut fed = 0usize;
        loop {
            let buf = match reader.fill_buf() {
                Ok(buf) => buf,
                Err(e) => {
                    done = true;
                    return Some(Err(io_err(e)));
                }
            };
            if buf.is_empty() {
                if reader.inner.limit() == 0 {
                    reader.inner.set_limit(u64::MAX);
                    if decoder.is_empty() || decoder.has_partial_record() {
                        continue;
                    }
                }
                break;
            }
            let line_end = if fed >= BATCH_BYTES {
                memchr::memchr(b'\n', buf)
            } else {
                None
            };
            let end = match line_end {
                Some(at) => at + 1,
                None if fed >= BATCH_BYTES => buf.len(),
                None => buf.len().min(BATCH_BYTES - fed),
            };
            let consumed = match decoder.decode(&buf[..end]) {
                Ok(n) => n,
                Err(e) => {
                    done = true;
                    return Some(Err(arrow_err(e)));
                }
            };
            if let Err(e) = charge.feed(&buf[..consumed]) {
                done = true;
                return Some(Err(e));
            }
            reader.consume(consumed);
            fed += consumed;
            if consumed < end || (line_end.is_some() && !decoder.has_partial_record()) {
                break;
            }
        }
        if let Err(e) = charge.settle() {
            done = true;
            return Some(Err(e));
        }
        let grid = match charge.grid(decoder.len()) {
            Ok(grid) => grid,
            Err(e) => {
                done = true;
                return Some(Err(e));
            }
        };
        let flushed = decoder.flush();
        drop(grid);
        charge.release();
        match flushed {
            Ok(Some(batch)) => Some(Ok(batch)),
            Ok(None) => {
                done = true;
                None
            }
            Err(e) => {
                done = true;
                Some(Err(arrow_err(e)))
            }
        }
    }))
}

pub(super) fn read_error(path: &Path, e: arrow::error::ArrowError) -> IqlebError {
    let message = e.to_string();
    if let Some(key) = late_key_from_arrow_message(&message) {
        return late_key_error(&key, None);
    }
    match decode_error_field(&message) {
        Some(column) => IqlebError::ValueOutOfRange {
            column,
            also: Vec::new(),
            rejected: Vec::new(),
            detail: Detail::foreign(message),
        },
        None => IqlebError::read(path, e),
    }
}

pub(super) fn decode_error_field(message: &str) -> Option<String> {
    let after = message.split("field '").nth(1)?;
    let name: String = after.chars().take_while(|&c| c != '\'').collect();
    (!name.is_empty()).then_some(name)
}
