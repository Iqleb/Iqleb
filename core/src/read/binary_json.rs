mod bson;
mod cbor;
mod input;
mod msgpack;
mod values;

use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use self::input::{Fault, Input};
use super::guard::Budget;
use super::json::tree::{record_bytes, Record};
use super::json::{
    find_late_key, late_key_error, JsonBatcher, JsonColumns, NestedLedger, MAX_JSON_BATCH_BYTES,
};
use super::{
    text_parallel, BatchSource, SchemaScope, BATCH_SIZE, DISCOVERY_TICK, INFER_SAMPLE_ROWS,
};
use crate::cancel::{self, ConversionCancellation};
use crate::format::InputFormat;
use crate::types::check_duplicate_columns;
use crate::{Detail, IqlebError, Position};

const RECORDS_STAGE: &str = "binary JSON records";
const MAX_HELD_BYTES: u64 = if cfg!(test) { 1 << 20 } else { 256 << 20 };

trait Records: Send {
    fn next(&mut self) -> Result<Option<Record>, Fault>;
    fn offset(&self) -> u64;
}

struct Stream {
    records: Box<dyn Records>,
    path: std::path::PathBuf,
    label: &'static str,
    count: usize,
}

impl Stream {
    fn open(path: &Path, format: InputFormat, counter: Arc<AtomicU64>) -> Result<Self, IqlebError> {
        let file = File::open(path).map_err(|e| IqlebError::io(path, e))?;
        let length = file.metadata().map_err(|e| IqlebError::io(path, e))?.len();
        let input = Input::new(BufReader::new(file), length, counter);
        let (records, label): (Box<dyn Records>, _) = match format {
            InputFormat::Msgpack => (Box::new(msgpack::MessagePack::new(input)), "MessagePack"),
            InputFormat::Bson => (Box::new(bson::Bson::new(input)), "BSON"),
            _ => (Box::new(cbor::Cbor::new(input)), "CBOR"),
        };
        Ok(Self {
            records,
            path: path.to_path_buf(),
            label,
            count: 0,
        })
    }

    fn next(&mut self) -> Result<Option<(usize, Record)>, IqlebError> {
        match self.records.next() {
            Ok(Some(record)) => {
                self.count += 1;
                Ok(Some((self.count, record)))
            }
            Ok(None) => Ok(None),
            Err(Fault::Io(error)) => Err(IqlebError::io(&self.path, error)),
            Err(Fault::Bad(message)) => Err(IqlebError::InvalidData {
                path: self.path.display().to_string(),
                expected: Detail::name(self.label),
                detail: Detail::json_refused(format!(
                    "record {}, byte {}: {message}",
                    self.count + 1,
                    self.records.offset()
                )),
            }),
        }
    }
}

pub(crate) fn open(
    path: &Path,
    format: InputFormat,
    force_string: &[String],
    scope: SchemaScope,
    cancellation: &ConversionCancellation,
) -> Result<BatchSource, IqlebError> {
    let stamp = text_parallel::stamp(path)?;
    let budget = Budget::for_conversion(path);
    let mut source = open_unguarded(
        path,
        format,
        force_string,
        scope,
        cancellation,
        &stamp,
        budget,
    )
    .map_err(|error| text_parallel::changed_or(path, &stamp, error))?;
    source.batches = text_parallel::guard_until_end(path.to_path_buf(), stamp, source.batches);
    Ok(source)
}

fn discover(
    path: &Path,
    format: InputFormat,
    scope: SchemaScope,
    cancellation: &ConversionCancellation,
) -> Result<JsonColumns, IqlebError> {
    let counter = Arc::new(AtomicU64::new(0));
    let mut stream = Stream::open(path, format, counter.clone())?;
    let mut cols = JsonColumns::default();
    let (limit, mut progress): (usize, Box<dyn FnMut(u64) + '_>) = match scope {
        SchemaScope::Complete(report) => (usize::MAX, Box::new(report)),
        SchemaScope::Sample => (INFER_SAMPLE_ROWS, Box::new(|_| {})),
    };
    while stream.count < limit {
        let Some((number, record)) = stream.next()? else {
            break;
        };
        cols.scan_record(path, &record, Position::Record(number))?;
        if number.is_multiple_of(DISCOVERY_TICK) {
            cancellation.checkpoint(path, cancel::PLANNING)?;
            progress(counter.load(Ordering::Relaxed));
        }
    }
    progress(counter.load(Ordering::Relaxed));
    if cols.names.is_empty() {
        return Err(IqlebError::EmptyInput {
            path: path.display().to_string(),
            detail: Detail::None,
        });
    }
    check_duplicate_columns(cols.names.iter().map(|name| name.as_str()))?;
    Ok(cols)
}

fn open_unguarded(
    path: &Path,
    format: InputFormat,
    force_string: &[String],
    scope: SchemaScope,
    cancellation: &ConversionCancellation,
    stamp: &text_parallel::FileStamp,
    budget: Budget,
) -> Result<BatchSource, IqlebError> {
    let cols = discover(path, format, scope, cancellation)?;
    text_parallel::ensure_unchanged(path, stamp)?;
    let ui_types = cols.ui_types_forcing(force_string);
    let schema = cols.schema_with(&ui_types);
    let note = cols.text_fallback_note();
    let bytes_read = Arc::new(AtomicU64::new(0));
    let progress_counter = bytes_read.clone();
    let mut stream = Stream::open(path, format, bytes_read.clone())?;
    let mut batcher = JsonBatcher::new(schema.clone(), cols.names, ui_types);
    let ledger = NestedLedger::new(budget.clone());
    let most_held = MAX_HELD_BYTES.min(budget.limit() / 4);
    let mut finished = false;
    let path_owned = path.to_path_buf();
    let schema_for_batches = schema.clone();
    let batches = std::iter::from_fn(move || {
        if finished {
            return None;
        }
        let first = stream.count;
        let mut records: Vec<Record> = Vec::with_capacity(BATCH_SIZE);
        let mut size = 0u64;
        let mut held_bytes = 0u64;
        let mut held = match budget.reserve(RECORDS_STAGE, 0) {
            Ok(held) => held,
            Err(error) => {
                finished = true;
                return Some(Err(error));
            }
        };
        let start = bytes_read.load(Ordering::Relaxed);
        while records.len() < BATCH_SIZE
            && size < MAX_JSON_BATCH_BYTES as u64
            && (records.is_empty() || held_bytes < most_held)
        {
            match stream.next() {
                Ok(Some((number, record))) => {
                    if let Some(key) = find_late_key(&record, schema_for_batches.fields()) {
                        finished = true;
                        return Some(Err(late_key_error(&key, Some(Position::Record(number)))));
                    }
                    let bytes = record_bytes(&record);
                    held_bytes += bytes;
                    if let Err(error) = held.extend(RECORDS_STAGE, bytes) {
                        finished = true;
                        return Some(Err(error));
                    }
                    records.push(record);
                    size = bytes_read.load(Ordering::Relaxed) - start;
                }
                Ok(None) => {
                    finished = true;
                    break;
                }
                Err(error) => {
                    finished = true;
                    return Some(Err(error));
                }
            }
        }
        if records.is_empty() {
            return None;
        }
        Some(batcher.build(
            &path_owned,
            records,
            move |i| Position::Record(first + i + 1),
            &ledger,
        ))
    });
    Ok(BatchSource {
        schema,
        total_rows: None,
        bytes_read: Some(progress_counter),
        batches: Box::new(batches),
        note,
        metadata_stats: None,
    })
}

#[cfg(test)]
mod tests;
