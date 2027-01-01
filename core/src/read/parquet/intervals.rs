use arrow::datatypes::{DataType, IntervalUnit};
use parquet::arrow::arrow_reader::{
    ArrowReaderMetadata, ArrowReaderOptions, ParquetRecordBatchReaderBuilder,
};
use parquet::basic::{ConvertedType, Repetition, Type as PhysicalType};
use parquet::file::metadata::ParquetMetaData;
use parquet::schema::types::Type;
use std::path::Path;
use std::sync::Arc;

use super::legacy_maps::with_root_fields;
use super::schema::{int96_as_micros, recorded_schema, without_dictionaries};
use crate::read::parquet_flagged::FlaggedFile;
use crate::{Detail, IqlebError};

fn recorded_leaves<'a>(data_type: &'a DataType, out: &mut Vec<&'a DataType>) {
    match data_type {
        DataType::Struct(fields) => fields
            .iter()
            .for_each(|field| recorded_leaves(field.data_type(), out)),
        DataType::List(item) | DataType::LargeList(item) | DataType::FixedSizeList(item, _) => {
            recorded_leaves(item.data_type(), out)
        }
        DataType::Map(entries, _) => recorded_leaves(entries.data_type(), out),
        leaf => out.push(leaf),
    }
}

pub(super) fn interval_columns(metadata: &ParquetMetaData) -> Result<Vec<usize>, IqlebError> {
    let file = metadata.file_metadata();
    let recorded = match recorded_schema(file) {
        Some(None) => return Ok(Vec::new()),
        Some(Some(schema)) => Some(schema),
        None => None,
    };
    let schema = file.schema_descr();
    let mut roots = Vec::new();
    for (leaf, column) in schema.columns().iter().enumerate() {
        if column.converted_type() != ConvertedType::INTERVAL {
            continue;
        }
        let root = schema.get_column_root(leaf);
        let root_index = schema.get_column_root_idx(leaf);
        let offset = (0..leaf)
            .rev()
            .take_while(|&earlier| schema.get_column_root_idx(earlier) == root_index)
            .count();
        let arrow_interval = recorded
            .as_ref()
            .and_then(|recorded| recorded.field_with_name(root.name()).ok())
            .is_some_and(|field| {
                let mut leaves = Vec::new();
                recorded_leaves(field.data_type(), &mut leaves);
                matches!(
                    leaves.get(offset),
                    Some(DataType::Interval(
                        IntervalUnit::YearMonth | IntervalUnit::DayTime
                    ))
                )
            });
        if arrow_interval {
            continue;
        }
        if !root.is_primitive() || root.get_basic_info().repetition() == Repetition::REPEATED {
            return Err(IqlebError::UnsupportedParquetColumn {
                column: root.name().to_string(),
                datatype: "INTERVAL".to_string(),
            });
        }
        roots.push(root_index);
    }
    Ok(roots)
}

pub(super) fn raw_intervals(
    path: &Path,
    source: FlaggedFile,
    metadata: &Arc<ParquetMetaData>,
    intervals: &[usize],
) -> Result<ParquetRecordBatchReaderBuilder<FlaggedFile>, IqlebError> {
    let invalid = |e| IqlebError::InvalidData {
        path: path.display().to_string(),
        expected: Detail::name("Parquet"),
        detail: Detail::foreign(e),
    };
    let metadata = Arc::unwrap_or_clone(metadata.clone());
    let fields = metadata
        .file_metadata()
        .schema_descr()
        .root_schema()
        .get_fields()
        .iter()
        .enumerate()
        .map(|(index, field)| {
            if !intervals.contains(&index) {
                return Ok(field.clone());
            }
            Type::primitive_type_builder(field.name(), PhysicalType::FIXED_LEN_BYTE_ARRAY)
                .with_repetition(field.get_basic_info().repetition())
                .with_length(12)
                .build()
                .map(Arc::new)
        })
        .collect::<Result<Vec<_>, _>>()
        .map_err(invalid)?;
    let raw = with_root_fields(metadata, fields).map_err(invalid)?;
    let raw = ArrowReaderMetadata::try_new(Arc::new(raw), ArrowReaderOptions::new())
        .map(int96_as_micros)
        .map(without_dictionaries)
        .map_err(invalid)?;
    Ok(ParquetRecordBatchReaderBuilder::new_with_metadata(
        source, raw,
    ))
}
