//! Parquet reader and schema normalization.

use arrow::array::RecordBatch;
use arrow::datatypes::{Schema, SchemaRef};
use arrow::error::ArrowError;
use parquet::arrow::arrow_reader::{
    ArrowReaderMetadata, ArrowReaderOptions, ParquetRecordBatchReaderBuilder,
};
use parquet::file::metadata::{ParquetMetaData, ParquetMetaDataReader};
use std::fs::File;
use std::io::{Seek, SeekFrom};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

mod changes;
mod dictionaries;
pub(in crate::read) use dictionaries::widest_plain_value;
mod errors;
mod groups;
mod intervals;
mod legacy_maps;
mod normalize;
mod pages;
mod schema;
mod stats;
mod texts;
mod unknown_annotation;
mod views;

#[cfg(test)]
mod batch_budget_tag_tests;

#[cfg(test)]
mod codec_refusal_tests;

#[cfg(test)]
mod dictionary_tests;

#[cfg(test)]
mod input_open_file_limit_tests;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod unknown_annotation_work_tests;

#[cfg(test)]
mod view_expansion_tests;

pub(crate) use self::changes::{column_change, column_change_noting};
pub(crate) use self::normalize::{normalize_batch, plan_for, Normalize};

use self::changes::annotation_changes;
use self::dictionaries::Expanded;
use self::errors::{footer_error, wide_integer_refusal};
use self::groups::{restore_batch, restored_schema};
use self::intervals::{interval_columns, raw_intervals};
use self::legacy_maps::with_list_element_maps;
use self::pages::{guarded, PanicGuardedPages};
use self::schema::{has_zero_width_list, int96_as_micros, trusted_hints, without_dictionaries};
use self::stats::answered;
use super::guard::batch_charge_limit;
use super::knockout;
use super::parquet_flagged::FlaggedFile;
use super::parquet_guard;
use super::BatchSource;
use super::{decimal_text, refuse_unit_overflow};
use crate::format::InputFormat;
use crate::note::{column_changes_note, ChangeClass, ColumnChange};
use crate::stats::Order;
use crate::types::check_duplicate_fields;
use crate::{Detail, IqlebError, ParquetStage};

const MAX_PREALLOCATED_COLUMNS: usize = 16 * 1024;
fn row_group_cumulative_sums(row_groups: impl Iterator<Item = (i64, i64)>) -> (Vec<u64>, Vec<u64>) {
    let mut cumulative_rows = Vec::new();
    let mut cumulative_bytes = Vec::new();
    let (mut rows_acc, mut bytes_acc) = (0u64, 0u64);
    for (num_rows, compressed_size) in row_groups {
        rows_acc = rows_acc.saturating_add(num_rows.max(0) as u64);
        bytes_acc = bytes_acc.saturating_add(compressed_size.max(0) as u64);
        cumulative_rows.push(rows_acc);
        cumulative_bytes.push(bytes_acc);
    }
    (cumulative_rows, cumulative_bytes)
}

fn decoded_footer(file: &mut File) -> parquet::errors::Result<(ParquetMetaData, Vec<String>)> {
    match ParquetMetaDataReader::new().parse_and_finish(&*file) {
        Ok(decoded) => Ok((decoded, Vec::new())),
        Err(error) => match parquet_guard::decode_oversized_footer(file)
            .or_else(|| parquet_guard::decode_tolerated_footer(file))
        {
            Some(decoded) => Ok((decoded?, Vec::new())),
            None => match unknown_annotation::decode(file) {
                Some((decoded, ignored)) => Ok((decoded?, ignored)),
                None => Err(error),
            },
        },
    }
}

pub(crate) fn load_metadata(
    path: &Path,
    file: &mut File,
) -> Result<(ArrowReaderMetadata, Vec<String>), IqlebError> {
    let (decoded, ignored) = decoded_footer(file).map_err(|e| footer_error(path, e))?;
    let decoded = parquet_guard::recovered(decoded).map_err(|e| footer_error(path, e))?;
    let decoded =
        parquet_guard::walked_extents(file, decoded).map_err(|e| footer_error(path, e))?;
    let decoded = with_list_element_maps(path, decoded)?;
    ArrowReaderMetadata::try_new(Arc::new(decoded), ArrowReaderOptions::new())
        .map(|metadata| (trusted_hints(metadata), ignored))
        .map_err(|e| footer_error(path, e))
}

pub(crate) fn zero_width_list_refusal(path: &Path, column: &str) -> IqlebError {
    IqlebError::InvalidData {
        path: path.display().to_string(),
        expected: Detail::name("Parquet"),
        detail: Detail::read_refused(format!(
            "column '{column}' holds a fixed-size list of width 0, which Parquet writers such as pyarrow store as one null element per row, so its values can't be read back as the empty lists the schema declares"
        )),
    }
}

pub(crate) fn open(path: &Path) -> Result<BatchSource, IqlebError> {
    open_with(path, false).map(|(source, _)| source)
}

pub(crate) fn open_ordered(path: &Path) -> Result<(BatchSource, Vec<Order>), IqlebError> {
    open_with(path, true)
}

fn open_with(path: &Path, marked_times: bool) -> Result<(BatchSource, Vec<Order>), IqlebError> {
    let mut file = File::open(path).map_err(|e| IqlebError::io(path, e))?;
    if !knockout::footer_walk_disabled() {
        guarded(path, ParquetStage::FooterPreflight, || {
            parquet_guard::check_footer_metadata(path, &mut file)
        })?;
    }
    file.seek(SeekFrom::Start(0))
        .map_err(|e| IqlebError::io(path, e))?;
    let (reader_metadata, ignored_unknown) = guarded(path, ParquetStage::FooterDecode, || {
        load_metadata(path, &mut file)
            .map(|(metadata, ignored)| (without_dictionaries(int96_as_micros(metadata)), ignored))
    })
    .map_err(|error| wide_integer_refusal(path, error))?;

    let mut file = File::open(path).map_err(|e| IqlebError::io(path, e))?;
    guarded(path, ParquetStage::FooterPreflight, || {
        parquet_guard::check_chunk_agreement(path, &mut file, reader_metadata.metadata())
    })?;
    let (compressed_flags, widest_row_bytes, listed_rows) = if knockout::page_headers_disabled() {
        (Vec::new(), 0, None)
    } else {
        guarded(path, ParquetStage::PageHeaders, || {
            parquet_guard::check_page_headers(path, &mut file, reader_metadata.metadata())
        })?
    };
    let total_rows = reader_metadata.metadata().file_metadata().num_rows().max(0) as u64;
    let (input_schema, empty_groups) = restored_schema(
        reader_metadata.schema(),
        reader_metadata
            .metadata()
            .file_metadata()
            .schema_descr()
            .root_schema(),
    );
    let restoring = input_schema.fields() != reader_metadata.schema().fields();
    if input_schema.fields().is_empty() {
        return Err(if empty_groups.is_empty() {
            IqlebError::EmptyInput {
                path: path.display().to_string(),
                detail: Detail::None,
            }
        } else {
            IqlebError::InvalidData {
                path: path.display().to_string(),
                expected: Detail::name("Parquet"),
                detail: Detail::read_refused(
                    "every column is an empty group of a shape Iqleb can't carry, and Parquet stores no values for an empty group, so there is nothing to convert",
                ),
            }
        });
    }
    check_duplicate_fields(input_schema.fields(), InputFormat::Parquet)?;
    if let Some(field) = input_schema
        .fields()
        .iter()
        .find(|field| has_zero_width_list(field.data_type()))
    {
        return Err(zero_width_list_refusal(path, field.name()));
    }
    let orders = crate::stats::orders_of(&input_schema);
    let intervals = interval_columns(reader_metadata.metadata())?;

    let file_len = file
        .metadata()
        .map(|m| m.len())
        .map_err(|e| IqlebError::io(path, e))?;
    let (cumulative_rows, cumulative_bytes) = row_group_cumulative_sums(
        reader_metadata
            .metadata()
            .row_groups()
            .iter()
            .map(|rg| (rg.num_rows(), rg.compressed_size())),
    );
    let bytes_read = Arc::new(AtomicU64::new(if cumulative_rows.is_empty() {
        file_len
    } else {
        0
    }));

    let mut plans = Vec::with_capacity(input_schema.fields().len().min(MAX_PREALLOCATED_COLUMNS));
    let mut fields = Vec::with_capacity(input_schema.fields().len().min(MAX_PREALLOCATED_COLUMNS));
    let mut changes: Vec<ColumnChange> = empty_groups
        .into_iter()
        .map(|column| {
            ColumnChange::new(
                column,
                ChangeClass::Value,
                "empty group left out (no values stored)",
            )
        })
        .collect();
    for field in input_schema.fields() {
        let (target, plan) = plan_for(field)?;
        changes.extend(column_change(
            field,
            matches!(plan, Normalize::NestedToJson),
        ));
        fields.push(super::projected_field(field, target));
        plans.push(plan);
    }
    changes.extend(annotation_changes(
        reader_metadata
            .metadata()
            .file_metadata()
            .schema_descr()
            .root_schema(),
    ));
    changes.extend(ignored_unknown.into_iter().map(|column| {
        ColumnChange::new(
            column,
            ChangeClass::Value,
            "UNKNOWN -> nulls (INTERVAL values ignored)",
        )
    }));
    let schema: SchemaRef = Arc::new(Schema::new_with_metadata(
        fields,
        input_schema.metadata().clone(),
    ));

    let stats_input_schema = input_schema.clone();
    let stats_schema = schema.clone();
    let stats_path = path.to_path_buf();
    let stats_metadata = reader_metadata.clone();
    let stats_flags = compressed_flags.clone();

    let source = FlaggedFile::new(file, compressed_flags);
    let hinted = if intervals.is_empty() {
        guarded(path, ParquetStage::PageHeaders, || {
            Ok(dictionaries::exact_path(
                FlaggedFile::new(
                    File::open(path).map_err(|e| IqlebError::io(path, e))?,
                    stats_flags.clone(),
                ),
                &reader_metadata,
                batch_charge_limit(),
            ))
        })?
    } else {
        None
    };
    let builder = if intervals.is_empty() {
        ParquetRecordBatchReaderBuilder::new_with_metadata(
            source,
            hinted.clone().unwrap_or_else(|| reader_metadata.clone()),
        )
    } else {
        guarded(path, ParquetStage::FooterDecode, || {
            raw_intervals(path, source, reader_metadata.metadata(), &intervals)
        })?
    };
    let batch_rows = dictionaries::batch_rows_within(path, widest_row_bytes, batch_charge_limit())?;
    let batch_rows = dictionaries::aligned_rows(batch_rows, listed_rows);
    let reader = builder
        .with_batch_size(batch_rows)
        .build()
        .map_err(|e| IqlebError::read(path, e))?;
    let reader: Box<dyn Iterator<Item = Result<RecordBatch, ArrowError>> + Send> =
        if hinted.is_some() {
            Box::new(Expanded::new(reader, path.to_path_buf()))
        } else {
            Box::new(reader)
        };
    let reader = PanicGuardedPages {
        inner: Some(reader),
        stage: ParquetStage::PageData,
        path: path.to_path_buf(),
        metadata: reader_metadata,
        rows: 0,
        expected_rows: total_rows,
    };

    let restored_for_iter = input_schema.clone();
    let schema_for_iter = schema.clone();
    let bytes_read_for_iter = bytes_read.clone();
    let path_for_iter = path.to_path_buf();
    let mut rows_yielded = 0u64;
    let mut row_groups_done = 0usize;
    let batches = reader.map(move |batch| {
        batch.and_then(|batch| {
            let batch = if restoring {
                restore_batch(batch, &restored_for_iter)
                    .map_err(|e| IqlebError::read(&path_for_iter, e))?
            } else {
                batch
            };
            rows_yielded += batch.num_rows() as u64;
            while row_groups_done < cumulative_rows.len()
                && cumulative_rows[row_groups_done] <= rows_yielded
            {
                row_groups_done += 1;
            }
            let bytes_so_far = if row_groups_done >= cumulative_rows.len() {
                file_len
            } else if row_groups_done == 0 {
                0
            } else {
                cumulative_bytes[row_groups_done - 1]
            };
            bytes_read_for_iter.store(bytes_so_far, Ordering::Relaxed);
            normalize_batch(
                &path_for_iter,
                &schema_for_iter,
                &plans,
                marked_times,
                batch,
            )
        })
    });

    let source = BatchSource {
        schema,
        total_rows: Some(total_rows),
        bytes_read: Some(bytes_read),
        batches: Box::new(batches),
        note: column_changes_note(changes),
        metadata_stats: Some(Box::new(move || {
            guarded(&stats_path, ParquetStage::FooterDecode, || {
                Ok(answered(
                    &stats_path,
                    &stats_metadata,
                    stats_flags,
                    &stats_input_schema,
                    &stats_schema,
                ))
            })
            .ok()
            .flatten()
        })),
    };
    Ok((source, orders))
}
