// Parallel Parquet row-group encoding.

use parquet::arrow::arrow_writer::ArrowWriter;
use parquet::arrow::ArrowSchemaConverter;
use std::collections::{HashMap, VecDeque};
use std::io::BufWriter;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::mpsc::sync_channel;
use std::sync::Arc;

use super::{schema_text, Destination};

use crate::convert::admission::{batch_bytes, bounded_to, Credits, Limits, MAX_BATCH_BYTES, MIB};
use crate::convert::MAX_PARQUET_ENCODE_JOBS;
use crate::format::Codec;
use crate::progress::{Progress, ProgressThrottle};
use crate::read::BatchSource;
use crate::IqlebError;

use batches::{compact, group_batch_bytes, null_row};
use encoding::{Encoding, GroupEncoder, RowGroupJob};
use refusals::{encode_failure, refusal, workers_terminated};
use settings::{column_workspace_bytes, compression, encode_jobs, group_rows, writer_properties};

mod batches;
mod encoding;
mod flat;
mod pages;
#[cfg(test)]
mod refusal_tests;
mod refusals;
mod settings;
#[cfg(test)]
mod tests;
mod widen;

const GROUP_INPUT_BYTES: usize = 32 * MIB;
const ENCODED_GROUP_BYTES: usize = 32 * MIB;
const ENCODER_WORK_BYTES: usize = 32 * MIB;
pub(crate) const ENCODE_MEMORY_BYTES: usize = 512 * MIB;
const METADATA_BYTES: usize = 64 * MIB;
const DEFAULT_ENCODER_COLUMNS: usize = 16;
const DICTIONARY_COLUMN_WORK_BYTES: usize = 80 * 1024;
const PLAIN_COLUMN_WORK_BYTES: usize = 1024;
const PAGE_STORE_COLUMN_BYTES: usize = 4 * 1024;
const MAX_ROW_GROUPS: usize = 32_767;

pub(crate) fn write<F: FnMut(Progress)>(
    source: BatchSource,
    dest: Destination<'_>,
    codec: Codec,
    row_group_size: usize,
    parquet_jobs: Option<usize>,
    progress: &mut ProgressThrottle<F>,
) -> Result<(), IqlebError> {
    write_with_jobs(
        source,
        dest,
        codec,
        row_group_size,
        progress,
        encode_jobs(parquet_jobs),
    )
}

struct EncodeControl {
    jobs: usize,
    result_capacity: usize,
    #[cfg(test)]
    before_encode: Option<Arc<dyn Fn(usize) + Send + Sync>>,
    #[cfg(test)]
    credits: Option<Arc<Credits>>,
    #[cfg(test)]
    metadata_bytes: Option<usize>,
}

fn write_with_jobs<F: FnMut(Progress)>(
    source: BatchSource,
    dest: Destination<'_>,
    codec: Codec,
    row_group_size: usize,
    progress: &mut ProgressThrottle<F>,
    jobs: usize,
) -> Result<(), IqlebError> {
    write_controlled(
        source,
        dest,
        codec,
        row_group_size,
        progress,
        EncodeControl {
            jobs,
            result_capacity: jobs.max(1),
            #[cfg(test)]
            before_encode: None,
            #[cfg(test)]
            credits: None,
            #[cfg(test)]
            metadata_bytes: None,
        },
    )
}

fn write_controlled<F: FnMut(Progress)>(
    source: BatchSource,
    dest: Destination<'_>,
    codec: Codec,
    row_group_size: usize,
    progress: &mut ProgressThrottle<F>,
    control: EncodeControl,
) -> Result<(), IqlebError> {
    let source = widen::widen_zero_size_fixed(source, dest.display);
    let arrow_schema = source.schema.clone();
    let known_rows = source.total_rows;
    let columns = ArrowSchemaConverter::new()
        .convert(&arrow_schema)
        .map_err(|e| IqlebError::write_error(dest.display, e))?
        .num_columns();
    let budget = crate::convert::resources::current()
        .map_or(ENCODE_MEMORY_BYTES, |allocation| allocation.parquet_memory);
    let scaled = |bytes: usize| budget / (ENCODE_MEMORY_BYTES / bytes);
    let refuse = |stage: &str, bytes: usize, limit: usize| {
        refusal(dest.display, budget, stage, bytes, limit)
    };
    let batch_limit = scaled(MAX_BATCH_BYTES);
    let group_bytes = scaled(GROUP_INPUT_BYTES);
    let encoded_bytes =
        scaled(ENCODED_GROUP_BYTES).max(columns.saturating_mul(PAGE_STORE_COLUMN_BYTES));
    schema_text::admit(&arrow_schema, dest.display, budget)?;
    let (admission_bytes, minimum_bytes, dictionary) = schema_admission(columns, budget);
    if minimum_bytes > admission_bytes {
        return Err(refuse(
            "Parquet schema encoders",
            minimum_bytes,
            admission_bytes,
        ));
    }
    let one_row_bytes = group_batch_bytes(&null_row(&arrow_schema))
        .saturating_mul(5)
        .saturating_add(minimum_bytes);
    if one_row_bytes > admission_bytes {
        return Err(refuse(
            &format!("Parquet row of {columns} columns"),
            one_row_bytes,
            admission_bytes,
        ));
    }
    let group_input_limit = (admission_bytes - minimum_bytes) / 5;
    let file = crate::claim::create_staged(dest.path)
        .map_err(|e| IqlebError::write_error(dest.display, e))?;
    let flat = || {
        (dictionary && flat::encodes_all(&arrow_schema))
            .then(|| {
                flat::FlatEncoder::new(
                    compression(codec),
                    columns,
                    columns > DEFAULT_ENCODER_COLUMNS,
                )
            })
            .flatten()
    };
    let props = writer_properties(codec, row_group_size, columns, dictionary);
    let (mut file_writer, _) =
        ArrowWriter::try_new(BufWriter::new(file), arrow_schema.clone(), Some(props))
            .map_err(|e| IqlebError::write_error(dest.display, e))?
            .into_serialized_writer()
            .map_err(|e| IqlebError::write_error(dest.display, e))?;
    let jobs = control.jobs.min(MAX_PARQUET_ENCODE_JOBS);
    let write_result = std::thread::scope(|scope| -> Result<(), IqlebError> {
        #[cfg(test)]
        let metadata_limit = control.metadata_bytes.unwrap_or(scaled(METADATA_BYTES));
        #[cfg(not(test))]
        let metadata_limit = scaled(METADATA_BYTES);
        let metadata = pages::MetadataBudget::new(metadata_limit);
        let mut job_txs = Vec::with_capacity(jobs);
        let duplicated = cfg!(debug_assertions)
            && std::env::var("IQLEB_PARQUET_TEST_DUPLICATE_ROW_GROUP").as_deref() == Ok("1");
        let copies = if duplicated { 4 } else { 1 };
        let (result_tx, result_rx) = sync_channel(control.result_capacity * copies);
        let mut handles = Vec::with_capacity(jobs);
        let budgets = std::iter::repeat_with(|| pages::PageBudget::new(encoded_bytes))
            .take(MAX_PARQUET_ENCODE_JOBS)
            .collect::<Vec<_>>();
        for _ in 0..jobs {
            let (job_tx, job_rx) = sync_channel::<Arc<RowGroupJob>>(1);
            let mut encoder = GroupEncoder::new(
                &file_writer,
                arrow_schema.clone(),
                flat(),
                &budgets,
                metadata.clone(),
            );
            let result_tx = result_tx.clone();
            #[cfg(test)]
            let before_encode = control.before_encode.clone();
            let spawned = std::thread::Builder::new().spawn_scoped(scope, move || {
                for job in job_rx {
                    let encoded = catch_unwind(AssertUnwindSafe(|| {
                        #[cfg(test)]
                        if let Some(hook) = &before_encode {
                            hook(job.index);
                        }
                        #[cfg(debug_assertions)]
                        {
                            if std::env::var("IQLEB_PARQUET_TEST_WORKER_PANIC").as_deref()
                                == Ok("1")
                            {
                                panic!("injected parquet worker panic");
                            }
                        }
                        encoder
                            .encode(&job)
                            .map_err(|e| encode_failure(dest, budget, columns, job.index + 1, e))
                    }))
                    .unwrap_or_else(|_| Err(workers_terminated(dest)));
                    let index = job.index;
                    drop(job);
                    let Some(encoded) = encoded.transpose() else {
                        continue;
                    };
                    let failed = encoded.is_err();
                    if result_tx.send((index, encoded)).is_err() {
                        break;
                    }
                    if duplicated && result_tx.send((index, Ok(Vec::new()))).is_err() {
                        break;
                    }
                    if failed {
                        break;
                    }
                }
            });
            match spawned {
                Ok(handle) => {
                    job_txs.push(job_tx);
                    handles.push(handle);
                }
                Err(_) => break,
            }
        }
        drop(result_tx);
        let jobs = handles.len();
        let inline = (jobs == 0).then(|| {
            GroupEncoder::new(
                &file_writer,
                arrow_schema.clone(),
                flat(),
                &budgets,
                metadata,
            )
        });
        let window = Credits::new(Limits {
            items: jobs.max(1),
            bytes: admission_bytes,
        });
        #[cfg(test)]
        let window = control.credits.unwrap_or(window);
        let mut encoding = Encoding {
            inline,
            job_txs,
            shares_columns: flat().is_some(),
            result_rx,
            finished: HashMap::new(),
            next: 0,
            sent: 0,
            credits: VecDeque::new(),
            window,
            minimum_bytes,
            admission_bytes,
            budget,
            columns,
            file_writer: &mut file_writer,
            dest,
        };
        let drive_result = (|| {
            let mut current = Vec::new();
            let mut rows = 0;
            let mut bytes = 0usize;
            for batch in bounded_to(dest.display, source.batches, batch_limit) {
                let batch = batch?;
                let backing_bytes = batch_bytes(&batch);
                if backing_bytes > batch_limit {
                    return Err(refuse("Parquet input batch", backing_bytes, batch_limit));
                }
                progress.add(batch.num_rows() as u64);
                let mut offset = 0;
                while offset < batch.num_rows() {
                    let row_group_size = group_rows(row_group_size, known_rows, encoding.sent);
                    let mut take = (row_group_size - rows).min(batch.num_rows() - offset);
                    let (part, charge) = loop {
                        let mut part = batch.slice(offset, take);
                        let mut charge = group_batch_bytes(&part);
                        if charge > group_input_limit && take < batch.num_rows() {
                            part = compact(&part)
                                .map_err(|e| IqlebError::write_error(dest.display, e))?;
                            charge = group_batch_bytes(&part);
                        }
                        if charge <= group_input_limit {
                            break (part, charge);
                        }
                        if take == 1 {
                            return Err(refuse(
                                &format!("Parquet row group of {columns} columns"),
                                charge.saturating_mul(5).saturating_add(minimum_bytes),
                                admission_bytes,
                            ));
                        }
                        take = take.div_ceil(2);
                    };
                    if !current.is_empty()
                        && bytes.saturating_add(charge) > group_bytes.min(group_input_limit)
                    {
                        encoding.dispatch(std::mem::take(&mut current))?;
                        rows = 0;
                        bytes = 0;
                        continue;
                    }
                    if charge > batch_limit {
                        return Err(refuse(
                            "Parquet batch and level buffers",
                            charge,
                            batch_limit,
                        ));
                    }
                    current.reserve_exact(1);
                    current.push(part);
                    rows += take;
                    bytes += charge;
                    offset += take;
                    if rows == row_group_size || bytes >= group_bytes {
                        encoding.dispatch(std::mem::take(&mut current))?;
                        rows = 0;
                        bytes = 0;
                    }
                }
                encoding.collect_available()?;
            }
            if !current.is_empty() {
                encoding.dispatch(current)?;
            }
            encoding.job_txs.clear();
            while encoding.receive()? {}
            encoding
                .file_writer
                .finish()
                .map_err(|e| IqlebError::write_error(dest.display, e))?;
            Ok(())
        })();
        drop(encoding);
        for handle in handles {
            if handle.join().is_err() && drive_result.is_ok() {
                return Err(workers_terminated(dest));
            }
        }
        drive_result
    });
    drop(file_writer);
    if write_result.is_err() && dest.path != dest.display {
        let _ = std::fs::remove_file(dest.path);
    }
    write_result
}

fn schema_admission(columns: usize, budget: usize) -> (usize, usize, bool) {
    let scaled = |bytes: usize| budget / (ENCODE_MEMORY_BYTES / bytes);
    let batch_limit = scaled(MAX_BATCH_BYTES);
    let encoded_bytes =
        scaled(ENCODED_GROUP_BYTES).max(columns.saturating_mul(PAGE_STORE_COLUMN_BYTES));
    let fixed_bytes = scaled(ENCODER_WORK_BYTES).saturating_add(encoded_bytes);
    let admission_bytes = budget - scaled(METADATA_BYTES) - 2 * batch_limit;
    let dictionary =
        column_workspace_bytes(columns, true).saturating_add(fixed_bytes) <= admission_bytes;
    let minimum_bytes = column_workspace_bytes(columns, dictionary).saturating_add(fixed_bytes);
    (admission_bytes, minimum_bytes, dictionary)
}

const RECORD_CHARGE_PER_WRITER_BYTE: usize = 3;

pub(crate) fn record_bound(schema: &arrow::datatypes::Schema) -> Option<u64> {
    let allocation =
        crate::convert::resources::current().filter(|allocation| allocation.parquet)?;
    let columns = ArrowSchemaConverter::new()
        .convert(schema)
        .ok()?
        .num_columns();
    let (admission_bytes, minimum_bytes, _) = schema_admission(columns, allocation.parquet_memory);
    let writable = admission_bytes.checked_sub(minimum_bytes)? / 5;
    u64::try_from(writable.saturating_mul(RECORD_CHARGE_PER_WRITER_BYTE)).ok()
}

pub(crate) fn record_refusal(
    display: &std::path::Path,
    stage: &str,
    bytes: u64,
    limit: u64,
) -> IqlebError {
    let budget = crate::convert::resources::current()
        .map_or(ENCODE_MEMORY_BYTES, |allocation| allocation.parquet_memory);
    refusal(
        display,
        budget,
        stage,
        usize::try_from(bytes).unwrap_or(usize::MAX),
        usize::try_from(limit).unwrap_or(usize::MAX),
    )
}

pub(crate) fn check_columns(columns: usize, display: &std::path::Path) -> Result<(), IqlebError> {
    let budget = crate::convert::resources::current()
        .map_or(ENCODE_MEMORY_BYTES, |allocation| allocation.parquet_memory);
    let (admission_bytes, minimum_bytes, _) = schema_admission(columns, budget);
    if minimum_bytes > admission_bytes {
        return Err(refusal(
            display,
            budget,
            "Parquet schema encoders",
            minimum_bytes,
            admission_bytes,
        ));
    }
    Ok(())
}
