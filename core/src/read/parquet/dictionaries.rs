use arrow::array::{ArrayRef, RecordBatch, UInt32Array};
use arrow::compute::{cast, take};
use arrow::datatypes::{DataType, FieldRef, Schema};
use arrow::error::ArrowError;
use parquet::arrow::arrow_reader::ArrowReaderMetadata;
use parquet::basic::Type as PhysicalType;
use parquet::column::page::Page;
use parquet::file::metadata::ParquetMetaData;
use parquet::file::properties::ReaderProperties;
use parquet::file::reader::RowGroupReader;
use parquet::file::serialized_reader::SerializedRowGroupReader;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::schema::dictionary_hinted;
use crate::convert::admission::too_large;
use crate::read::guard::{batch_charge_limit, shrunk_batches};
use crate::read::parquet_flagged::FlaggedFile;
use crate::read::BATCH_SIZE;
use crate::IqlebError;

pub(super) struct Expanded<I> {
    inner: I,
    pending: VecDeque<RecordBatch>,
    limit: u64,
    path: PathBuf,
}

impl<I> Expanded<I> {
    pub(super) fn new(inner: I, path: PathBuf) -> Self {
        Self {
            inner,
            pending: VecDeque::new(),
            limit: batch_charge_limit(),
            path,
        }
    }
}

pub(super) fn plain_field(field: &FieldRef) -> FieldRef {
    Arc::new(
        field
            .as_ref()
            .clone()
            .with_data_type(plain_type(field.data_type())),
    )
}

fn plain_type(data_type: &DataType) -> DataType {
    match data_type {
        DataType::Dictionary(_, value) => plain_type(value),
        DataType::Struct(fields) => DataType::Struct(fields.iter().map(plain_field).collect()),
        DataType::List(field) => DataType::List(plain_field(field)),
        DataType::LargeList(field) => DataType::LargeList(plain_field(field)),
        DataType::FixedSizeList(field, size) => DataType::FixedSizeList(plain_field(field), *size),
        DataType::Map(field, sorted) => DataType::Map(plain_field(field), *sorted),
        other => other.clone(),
    }
}

fn compacted(column: &ArrayRef) -> Result<ArrayRef, ArrowError> {
    if matches!(column.data_type(), DataType::Dictionary(..)) || column.data_type().is_primitive() {
        return Ok(column.clone());
    }
    let indices = UInt32Array::from_iter_values(0..column.len() as u32);
    take(column, &indices, None)
}

fn expanded(batch: RecordBatch) -> Result<RecordBatch, ArrowError> {
    let fields: Vec<_> = batch.schema().fields().iter().map(plain_field).collect();
    let columns = batch
        .columns()
        .iter()
        .zip(&fields)
        .map(|(column, field)| cast(&compacted(column)?, field.data_type()))
        .collect::<Result<Vec<_>, _>>()?;
    let schema = Schema::new_with_metadata(fields, batch.schema().metadata().clone());
    RecordBatch::try_new(Arc::new(schema), columns)
}

impl<I> Iterator for Expanded<I>
where
    I: Iterator<Item = Result<RecordBatch, ArrowError>>,
{
    type Item = Result<RecordBatch, ArrowError>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(batch) = self.pending.pop_front() {
                return Some(expanded(batch));
            }
            match self.inner.next()? {
                Err(error) => return Some(Err(error)),
                Ok(batch) => match shrunk_batches(&self.path, batch, self.limit) {
                    Ok(parts) => self.pending = parts.into(),
                    Err(error) => return Some(Err(ArrowError::ExternalError(Box::new(error)))),
                },
            }
        }
    }
}

pub(super) fn batch_rows_within(
    path: &Path,
    widest_row_bytes: u64,
    limit: u64,
) -> Result<usize, IqlebError> {
    if widest_row_bytes == 0 {
        return Ok(BATCH_SIZE);
    }
    if widest_row_bytes > limit {
        return Err(too_large(
            path,
            "a decoded row",
            usize::try_from(widest_row_bytes).unwrap_or(usize::MAX),
            limit as usize,
        ));
    }
    Ok(usize::try_from(limit / widest_row_bytes)
        .unwrap_or(BATCH_SIZE)
        .clamp(1, BATCH_SIZE))
}

pub(super) fn exceeds_charge(widest_row_bytes: u64, limit: u64) -> bool {
    widest_row_bytes.saturating_mul(BATCH_SIZE as u64) > limit
}

pub(super) fn aligned_rows(batch_rows: usize, listed: Option<usize>) -> usize {
    listed.map_or(batch_rows, |listed| 1 << batch_rows.min(listed).ilog2())
}

pub(in crate::read) fn widest_plain_value(page: &[u8]) -> u64 {
    let mut at = 0usize;
    let mut widest = 0usize;
    while at < page.len() {
        let Some(length) = page
            .get(at..at + 4)
            .and_then(|prefix| prefix.try_into().ok())
            .map(|prefix| u32::from_le_bytes(prefix) as usize)
        else {
            return page.len() as u64;
        };
        at += 4;
        match at.checked_add(length).filter(|end| *end <= page.len()) {
            Some(end) => at = end,
            None => return page.len() as u64,
        }
        widest = widest.max(length);
    }
    widest as u64
}

pub(super) fn widest_row_bytes(source: FlaggedFile, metadata: &ParquetMetaData) -> u64 {
    let source = Arc::new(source);
    let properties = Arc::new(ReaderProperties::builder().build());
    let mut widths = vec![0u64; metadata.file_metadata().schema_descr().num_columns()];
    for group in metadata.row_groups() {
        let Ok(reader) = SerializedRowGroupReader::new(
            Arc::clone(&source),
            group,
            None,
            Arc::clone(&properties),
        ) else {
            continue;
        };
        for (index, column) in group.columns().iter().enumerate() {
            if column.column_type() != PhysicalType::BYTE_ARRAY {
                continue;
            }
            let first = reader
                .get_column_page_reader(index)
                .ok()
                .and_then(|mut pages| pages.get_next_page().ok().flatten());
            if let Some(Page::DictionaryPage { buf, .. }) = first {
                widths[index] = widths[index].max(widest_plain_value(&buf));
            }
        }
    }
    widths.iter().sum()
}

pub(super) fn exact_path(
    source: FlaggedFile,
    metadata: &ArrowReaderMetadata,
    limit: u64,
) -> Option<ArrowReaderMetadata> {
    exceeds_charge(widest_row_bytes(source, metadata.metadata()), limit)
        .then(|| dictionary_hinted(metadata))
        .flatten()
}
