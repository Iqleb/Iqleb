//! JSON and JSONL readers with nested-value handling.
use arrow::array::RecordBatch;
use arrow::datatypes::SchemaRef;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

mod array_blocks;
mod batch;
mod blocks;
mod columns;
pub(crate) mod discovery;
mod elements;
mod errors;
pub(crate) mod flat;
mod infer;
mod keys;
mod nested_charge;
mod ordered;
mod splitter;
mod strict;
pub(crate) mod tree;

pub(crate) use batch::JsonBatcher;
pub(crate) use blocks::Blocks;
pub(crate) use columns::FlatSchema;
pub(crate) use errors::{
    find_late_key, late_key_error, late_key_from_arrow_message, record_too_large,
};
pub(crate) use infer::{wide_integer_marker, FieldFacts, JsonColumns, TypeAcc};
pub(crate) use nested_charge::{member_slots, ListPlan, NestedLedger, STREAM_ELEMENT_BYTES};
pub(crate) use ordered::{decode_workers, schema_workers_for, Ordered, SCHEMA_BLOCK_BYTES};
pub(crate) use strict::{
    comment_token, ends_inside_string, non_finite_message, non_finite_token, open_at_end,
    recursion_limit_exceeded, unpaired_surrogate, unpaired_surrogate_message, StrictValueSeed,
};

use array_blocks::ArrayBlocks;
use batch::BatchScratch;
use discovery::Discovery;
use flat::Scanner;
#[cfg(test)]
use serde::de::DeserializeSeed;
use splitter::{detect_top_level, ArraySplitter, TopLevel};
use strict::parse_element;
use tree::Record;
#[cfg(test)]
use tree::{Json, Literals};

use super::guard::Budget;
use super::{
    encoding, guard, open_after_bom, text_parallel, BatchSource, SchemaScope, TextInput,
    TextReader, BATCH_SIZE, DISCOVERY_TICK, INFER_SAMPLE_ROWS,
};
use crate::cancel::{self, ConversionCancellation};
use crate::types::{check_duplicate_columns, UiType};
use crate::{Detail, IqlebError, Ours, Position, ValueType};

pub(crate) const MAX_INFERENCE_DEPTH: u32 = 32;

/// Ceiling on distinct top-level fields a JSON/JSONL schema may accumulate while sampling.
pub(crate) const MAX_JSON_SCHEMA_FIELDS: usize = 4_096;

/// Ceiling on the cumulative byte cost of field names and nested type metadata sampled while
/// inferring a JSON/JSONL schema — top-level name bytes, plus the node/name footprint each
/// column's nested type tree gains as sampling proceeds. Bounds both "unlimited keys" spread
/// across many top-level fields and unlimited fan-out inside one nested column.
pub(crate) const MAX_JSON_SCHEMA_BYTES: usize = 1024 * 1024;

/// Ceiling on the raw byte size of a single JSON record (one array element) or JSONL line,
/// checked before it is deserialized.
pub(crate) const MAX_JSON_RECORD_BYTES: usize = 16 * 1024 * 1024;

/// Ceiling on the cumulative raw byte size of records a manual decode path holds in memory
/// before flushing them into a RecordBatch, independent of row count.
pub(crate) const MAX_JSON_BATCH_BYTES: usize = 16 * 1024 * 1024;

pub(crate) fn open(
    path: &Path,
    force_string: &[String],
    scope: SchemaScope,
    cancellation: &ConversionCancellation,
) -> Result<BatchSource, IqlebError> {
    let stamp = text_parallel::stamp(path)?;
    let mut source = open_unguarded(path, force_string, scope, cancellation, &stamp)
        .map_err(|error| text_parallel::changed_or(path, &stamp, error))?;
    source.batches = text_parallel::guard_until_end(path.to_path_buf(), stamp, source.batches);
    Ok(source)
}

fn open_unguarded(
    path: &Path,
    force_string: &[String],
    scope: SchemaScope,
    cancellation: &ConversionCancellation,
    stamp: &text_parallel::FileStamp,
) -> Result<BatchSource, IqlebError> {
    let (wrapper_key, left_out) = match detect_top_level(path)? {
        TopLevel::Array => (None, Vec::new()),
        TopLevel::Wrapped(key, left_out) => (Some(key), left_out),
    };
    let note = wrapper_key.as_ref().map(|key| {
        crate::Note::new(
            format!(
                "Read the array under key '{key}' — the largest array of objects in the \
                 top-level JSON object."
            ),
            crate::NoteDetail {
                key: Some(key.clone()),
                ..crate::NoteDetail::new(crate::NoteKind::JsonWrapper)
            },
        )
    });

    let budget = Budget::for_conversion(path);
    let mut split_limits = None;
    let complete = matches!(scope, SchemaScope::Complete(_));
    let (cols, sample, splitter, bytes_read) = match scope {
        SchemaScope::Complete(progress) => {
            let workers = schema_workers_for(path);
            let split = match wrapper_key {
                None => ArrayBlocks::discover(path, workers, progress, cancellation)?,
                Some(_) => None,
            };
            let blocks = match split {
                Some(split) => {
                    split_limits = Some(split.limits);
                    Some(split.columns)
                }
                None => {
                    discover_blocks(path, workers, &wrapper_key, progress, cancellation, &budget)?
                }
            };
            let cols = match blocks {
                Some(cols) => cols,
                None => discover(path, wrapper_key.clone(), progress, cancellation, &budget)?,
            };
            #[cfg(test)]
            text_parallel::after_first_pass();
            text_parallel::ensure_unchanged(path, stamp)?;
            let (TextInput { reader, trip }, bytes_read) = super::open_after_bom_counted(path)?;
            let splitter = ArraySplitter::new(reader, path.to_path_buf(), wrapper_key, trip);
            let sample = Sample {
                records: Vec::new(),
                ledger: NestedLedger::new(budget.clone()),
            };
            (cols, sample, splitter, bytes_read)
        }
        SchemaScope::Sample => {
            let (TextInput { reader, trip }, bytes_read) = super::open_after_bom_counted(path)?;
            let mut splitter = ArraySplitter::new(reader, path.to_path_buf(), wrapper_key, trip);
            let (cols, sample) = sample_schema(path, &mut splitter, &budget)?;
            (cols, sample, splitter, bytes_read)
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
    let direct = !cols.needs_value_stringify(&ui_types);
    let note = join_notes(note, cols.text_fallback_note());
    let note = crate::Note::combine(
        note.into_iter()
            .chain(left_out)
            .chain(cols.sparse_note())
            .collect(),
    );
    let flat = FlatSchema::new(&schema).filter(|_| complete && direct);
    if let Some(flat) = flat {
        if let Some(limits) = split_limits.filter(|limits| limits.suit(flat.row_bytes())) {
            let (input, bytes_read) = super::open_after_bom_counted(path)?;
            let batches = Box::new(array_blocks::stream(path, flat, limits, input));
            return Ok(BatchSource::streamed(schema, note, batches, bytes_read));
        }
        let (names, bounded) = (cols.names, schema.clone());
        let reference = move || {
            (
                JsonBatcher::new(bounded.clone(), names.clone(), ui_types.clone()),
                NestedLedger::new(budget.clone()).bounded_to(&bounded),
            )
        };
        let batches = Box::new(elements::stream(path, flat, reference, splitter));
        return Ok(BatchSource::streamed(schema, note, batches, bytes_read));
    }
    let batches = decode(
        path.to_path_buf(),
        splitter,
        schema.clone(),
        cols.names,
        ui_types,
        sample,
        direct,
    );

    Ok(BatchSource::streamed(
        schema,
        note,
        Box::new(batches),
        bytes_read,
    ))
}

fn join_notes(wrapper: Option<crate::Note>, fallback: Option<crate::Note>) -> Option<crate::Note> {
    match (wrapper, fallback) {
        (Some(wrapper), Some(mut fallback)) => {
            fallback.text = format!("{} {}", wrapper.text, fallback.text);
            fallback.detail.key = wrapper.detail.key;
            Some(fallback)
        }
        (wrapper, fallback) => wrapper.or(fallback),
    }
}

struct Sample {
    records: Vec<Record>,
    ledger: NestedLedger,
}

fn discover_blocks(
    path: &Path,
    workers: usize,
    wrapper_key: &Option<String>,
    progress: &mut dyn FnMut(u64),
    cancellation: &ConversionCancellation,
    budget: &Budget,
) -> Result<Option<JsonColumns>, IqlebError> {
    if workers < 2 {
        return Ok(None);
    }
    let (TextInput { reader, trip }, bytes_read) = super::open_after_bom_counted(path)?;
    let splitter = ArraySplitter::new(reader, path.to_path_buf(), wrapper_key.clone(), trip);
    let produce = elements::blocks(splitter, usize::MAX, SCHEMA_BLOCK_BYTES, 0);
    let (block_path, block_budget) = (path.to_path_buf(), budget.clone());
    let partial = Ordered::start(workers, produce, move |block: elements::Elements| {
        if block.failure.is_some() {
            return None;
        }
        let mut discovery = Discovery::new();
        let mut ledger = NestedLedger::new(block_budget.clone());
        let text = std::str::from_utf8(&block.bytes).ok()?;
        let mut scanner = Scanner::new(text);
        for (record, bytes, elem) in block.iter() {
            let start = scanner.position();
            let end = start + bytes.len();
            let flat = discovery.observe_flat(&block_path, &mut scanner, Position::Record(record));
            if flat {
                if scanner.position() != end {
                    return None;
                }
                continue;
            }
            scanner.move_to(end);
            discovery
                .observe_parsed(&block_path, bytes, Position::Record(record), || {
                    parse_element(&block_path, record, bytes, elem, &mut ledger)
                })
                .ok()?;
            ledger.release();
        }
        Some(discovery.columns())
    });
    let mut cols = JsonColumns::default();
    for block in partial {
        cancellation.checkpoint(path, cancel::PLANNING)?;
        let merged = block.and_then(|later| cols.merge(path, later));
        if merged.is_none() {
            return Ok(None);
        }
        progress(bytes_read.load(Ordering::Relaxed));
    }
    let complete = cols.rows > 0
        && check_duplicate_columns(cols.names.iter().map(|name| name.as_str())).is_ok();
    Ok(complete.then_some(cols))
}

/// Streams every record once, folding its keys and promoted types into the schema and
/// discarding it, so the decode pass that follows never meets a key or type it has not seen.
fn discover(
    path: &Path,
    wrapper_key: Option<String>,
    progress: &mut dyn FnMut(u64),
    cancellation: &ConversionCancellation,
    budget: &Budget,
) -> Result<JsonColumns, IqlebError> {
    let (TextInput { reader, trip }, bytes_read) = super::open_after_bom_counted(path)?;
    let mut splitter = ArraySplitter::new(reader, path.to_path_buf(), wrapper_key, trip);
    let mut discovery = Discovery::new();
    let mut ledger = NestedLedger::new(budget.clone());
    let mut records = 0usize;
    loop {
        match splitter.next_element()? {
            None => break,
            Some((bytes, elem)) => {
                records += 1;
                discovery.observe(path, bytes, Position::Record(records), || {
                    parse_element(path, records, bytes, elem, &mut ledger)
                })?;
                ledger.release();
            }
        }
        if records.is_multiple_of(DISCOVERY_TICK) {
            cancellation.checkpoint(path, cancel::PLANNING)?;
            progress(bytes_read.load(Ordering::Relaxed));
        }
    }
    progress(bytes_read.load(Ordering::Relaxed));
    if records == 0 {
        return Err(IqlebError::EmptyInput {
            path: path.display().to_string(),
            detail: Detail::ours(Ours::JsonArrayHasNoRecords),
        });
    }
    let cols = discovery.columns();
    check_duplicate_columns(cols.names.iter().map(|s| s.as_str()))?;
    Ok(cols)
}

/// Infers a provisional schema from the first `INFER_SAMPLE_ROWS` records, keeping them so the
/// traversal is not repeated. A key or type first seen after the sample is not represented.
fn sample_schema(
    path: &Path,
    splitter: &mut ArraySplitter<TextReader>,
    budget: &Budget,
) -> Result<(JsonColumns, Sample), IqlebError> {
    let mut cols = JsonColumns::default();
    let mut sample = Sample {
        records: Vec::new(),
        ledger: NestedLedger::new(budget.clone()),
    };
    while sample.records.len() < INFER_SAMPLE_ROWS {
        match splitter.next_element()? {
            None => break,
            Some((bytes, elem)) => {
                let record_no = sample.records.len() + 1;
                let record = parse_element(path, record_no, bytes, elem, &mut sample.ledger)?;
                cols.scan_record(path, &record, Position::Record(record_no))?;
                sample.records.push(record);
            }
        }
    }
    if sample.records.is_empty() {
        return Err(IqlebError::EmptyInput {
            path: path.display().to_string(),
            detail: Detail::ours(Ours::JsonArrayHasNoRecords),
        });
    }
    check_duplicate_columns(cols.names.iter().map(|s| s.as_str()))?;
    Ok((cols, sample))
}

/// Emits `sample` — the records a provisional pass already parsed — then the rest of the
/// array. A key missing from the schema fails here: after complete discovery it means the
/// input changed between the passes, and after sampling it is a key the sample never saw.
fn decode(
    path: PathBuf,
    mut splitter: ArraySplitter<TextReader>,
    schema: SchemaRef,
    names: Vec<String>,
    ui_types: Vec<UiType>,
    sample: Sample,
    direct: bool,
) -> impl Iterator<Item = Result<RecordBatch, IqlebError>> + Send {
    let Sample {
        records: mut sample,
        ledger,
    } = sample;
    let mut ledger = ledger.bounded_to(&schema);
    let sample_rows = sample.len();
    let mut emitted = 0usize;
    let mut finished = false;
    let mut batcher = JsonBatcher::new(schema, names, ui_types);
    std::iter::from_fn(move || {
        if finished {
            return None;
        }
        let start = emitted;
        let position = move |i: usize| Position::Record(start + i + 1);
        if emitted < sample_rows {
            let end = (emitted + BATCH_SIZE).min(sample_rows);
            emitted = end;
            let rows = sample.drain(..end - start).collect();
            let built = batcher.build(&path, rows, position, &ledger);
            if sample.is_empty() {
                ledger.release();
            }
            return Some(built);
        }
        let mut batch = BatchScratch {
            columns: batcher.scratch(0),
            wrong_type: None,
        };
        let (mut rows, mut batch_bytes) = (0, 0);
        while rows < BATCH_SIZE && batch_bytes < MAX_JSON_BATCH_BYTES {
            let element = match splitter.next_element() {
                Ok(Some(element)) => element,
                Ok(None) => {
                    finished = true;
                    break;
                }
                Err(e) => {
                    finished = true;
                    return Some(Err(e));
                }
            };
            rows += 1;
            batch_bytes += element.0.len();
            if let Err(e) = batcher.push(
                &mut batch,
                &path,
                element,
                start + rows,
                direct,
                &mut ledger,
            ) {
                finished = true;
                return Some(Err(e));
            }
        }
        if rows == 0 {
            return None;
        }
        emitted += rows;
        if let Some(error) = batch.wrong_type {
            return Some(Err(error));
        }
        let built = batcher.finish(&path, batch.columns, &ledger, &position);
        ledger.release();
        Some(built)
    })
}

fn value_type_of_first_byte(first: u8) -> ValueType {
    match first {
        b'n' => ValueType::JsonNull,
        b't' | b'f' => ValueType::JsonBoolean,
        b'"' => ValueType::JsonString,
        b'[' => ValueType::JsonArray,
        _ => ValueType::JsonNumber,
    }
}

pub(crate) fn json_value_type(value: &Value) -> ValueType {
    match value {
        Value::Null => ValueType::JsonNull,
        Value::Bool(_) => ValueType::JsonBoolean,
        Value::Number(_) => ValueType::JsonNumber,
        Value::String(_) => ValueType::JsonString,
        Value::Array(_) => ValueType::JsonArray,
        Value::Object(_) => ValueType::JsonObject,
    }
}

#[cfg(test)]
pub(crate) fn parse_json(text: &str) -> Json {
    let lits = Literals::new(text.as_bytes());
    let mut de = serde_json::Deserializer::from_str(text);
    StrictValueSeed {
        path: "",
        lits: &lits,
    }
    .deserialize(&mut de)
    .expect("valid JSON")
}

#[cfg(test)]
mod block_tests;
#[cfg(test)]
mod merge_scaling_tests;
#[cfg(test)]
mod merge_tests;
#[cfg(test)]
mod tests;
