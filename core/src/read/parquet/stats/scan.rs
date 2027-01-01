use arrow::array::RecordBatch;
use arrow::compute::cast;
use arrow::datatypes::{DataType, Field, Schema};
use parquet::arrow::arrow_reader::{ArrowReaderMetadata, ParquetRecordBatchReaderBuilder};
use parquet::arrow::ProjectionMask;
use parquet::errors::ParquetError;
use parquet::file::reader::ChunkReader;

use crate::read::BATCH_SIZE;
use crate::stats::StatsAccumulator;
use std::sync::Arc;

pub(super) const SCAN_BUDGET_BYTES: u64 = 256 << 20;

pub(super) type Extremes = (Option<String>, Option<String>);

pub(super) fn within_budget(used: u64, size: u64, budget: u64) -> bool {
    used.checked_add(size).is_some_and(|total| total <= budget)
}

pub(super) fn column_bytes(metadata: &ArrowReaderMetadata, leaf: usize) -> u64 {
    metadata
        .metadata()
        .row_groups()
        .iter()
        .map(|group| group.column(leaf).uncompressed_size().max(0) as u64)
        .fold(0, u64::saturating_add)
}

pub(super) fn scan_extremes<R: ChunkReader + 'static>(
    source: R,
    metadata: ArrowReaderMetadata,
    roots: &[usize],
) -> Result<Vec<Extremes>, ParquetError> {
    let mask = ProjectionMask::roots(
        metadata.metadata().file_metadata().schema_descr(),
        roots.iter().copied(),
    );
    let reader = ParquetRecordBatchReaderBuilder::new_with_metadata(source, metadata)
        .with_projection(mask)
        .with_batch_size(BATCH_SIZE)
        .build()?;
    let mut accumulator: Option<StatsAccumulator> = None;
    for batch in reader {
        let batch = normalized(&batch?)?;
        accumulator
            .get_or_insert_with(|| StatsAccumulator::new(&batch.schema(), &[]))
            .observe(&batch);
    }
    Ok(accumulator.map_or_else(
        || roots.iter().map(|_| (None, None)).collect(),
        |accumulator| {
            accumulator
                .finish()
                .into_iter()
                .map(|stats| (stats.min, stats.max))
                .collect()
        },
    ))
}

pub(super) fn scan_type(source: &DataType) -> Option<DataType> {
    match source {
        DataType::Utf8 | DataType::LargeUtf8 | DataType::Utf8View => Some(DataType::Utf8),
        DataType::Float16 | DataType::Float32 | DataType::Float64 => Some(DataType::Float64),
        DataType::UInt64 => Some(DataType::UInt64),
        DataType::Int8
        | DataType::Int16
        | DataType::Int32
        | DataType::Int64
        | DataType::UInt8
        | DataType::UInt16
        | DataType::UInt32 => Some(DataType::Int64),
        _ => None,
    }
}

fn normalized(batch: &RecordBatch) -> Result<RecordBatch, ParquetError> {
    let mut fields = Vec::new();
    let mut columns = Vec::new();
    for (field, column) in batch.schema().fields().iter().zip(batch.columns()) {
        let target = scan_type(field.data_type())
            .ok_or_else(|| ParquetError::General("column cannot be scanned".to_owned()))?;
        columns.push(cast(column, &target)?);
        fields.push(Field::new(field.name(), target, true));
    }
    Ok(RecordBatch::try_new(
        Arc::new(Schema::new(fields)),
        columns,
    )?)
}
