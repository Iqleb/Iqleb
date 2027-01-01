use arrow::array::{Array, ArrayRef, BooleanArray};
use arrow::compute::{cast_with_options, filter, CastOptions};
use arrow::datatypes::{DataType, Field, Schema};
use parquet::arrow::arrow_reader::statistics::StatisticsConverter;
use parquet::arrow::arrow_reader::ArrowReaderMetadata;
use parquet::basic::{SortOrder, Type as PhysicalType};
use parquet::file::metadata::{ParquetMetaData, RowGroupMetaData};
use parquet::schema::types::{ColumnDescriptor, SchemaDescriptor};
use std::collections::HashSet;
use std::fs::File;
use std::path::Path;

use self::scan::{column_bytes, scan_extremes, scan_type, within_budget, SCAN_BUDGET_BYTES};
use super::pages::guarded;
use crate::convert::resources::process_resources;
use crate::read::parquet_flagged::FlaggedFile;
use crate::read::BATCH_SIZE;
use crate::{ColumnStats, IqlebError, LeftOut, LeftOutReason, ParquetStage, StatsGaps};

const MAX_PREALLOCATED_COLUMNS: usize = 16 * 1024;

mod scan;

#[cfg(test)]
mod tests;

struct FooterStats {
    columns: Vec<ColumnStats>,
    candidates: Vec<(usize, usize, usize)>,
    left_out: Vec<LeftOut>,
}

pub(super) fn answered(
    path: &Path,
    metadata: &ArrowReaderMetadata,
    flags: Vec<u64>,
    input_schema: &Schema,
    normalized: &Schema,
) -> Option<(Vec<ColumnStats>, Option<StatsGaps>)> {
    answered_within(
        path,
        metadata,
        flags,
        input_schema,
        normalized,
        SCAN_BUDGET_BYTES,
    )
}

fn answered_within(
    path: &Path,
    metadata: &ArrowReaderMetadata,
    flags: Vec<u64>,
    input_schema: &Schema,
    normalized: &Schema,
    budget: u64,
) -> Option<(Vec<ColumnStats>, Option<StatsGaps>)> {
    let FooterStats {
        mut columns,
        candidates,
        mut left_out,
    } = metadata_stats(metadata.metadata(), input_schema, normalized)?;
    let mut chosen = Vec::new();
    let mut used = 0u64;
    for (idx, root, leaf) in candidates {
        let size = column_bytes(metadata, leaf);
        if within_budget(used, size, budget) {
            used += size;
            chosen.push((idx, root));
        } else {
            left_out.push(left_out_of(input_schema, idx, LeftOutReason::ScanLimit));
        }
    }
    let mut scanned = Vec::new();
    if !chosen.is_empty() {
        let roots: Vec<usize> = chosen.iter().map(|(_, root)| *root).collect();
        match scan_file(path, metadata, flags, &roots) {
            Some(found) => {
                for ((idx, _), (min, max)) in chosen.iter().zip(found) {
                    columns[*idx].min = min;
                    columns[*idx].max = max;
                    scanned.push(input_schema.field(*idx).name().clone());
                }
            }
            None => left_out.extend(
                chosen
                    .iter()
                    .map(|(idx, _)| left_out_of(input_schema, *idx, LeftOutReason::ScanFailed)),
            ),
        }
    }
    let gaps =
        (!scanned.is_empty() || !left_out.is_empty()).then_some(StatsGaps { scanned, left_out });
    Some((columns, gaps))
}

fn left_out_of(schema: &Schema, idx: usize, reason: LeftOutReason) -> LeftOut {
    LeftOut {
        column: schema.field(idx).name().clone(),
        reason,
    }
}

fn scan_file(
    path: &Path,
    metadata: &ArrowReaderMetadata,
    flags: Vec<u64>,
    roots: &[usize],
) -> Option<Vec<scan::Extremes>> {
    guarded(path, ParquetStage::PageData, || {
        let file = File::open(path).map_err(|e| IqlebError::io(path, e))?;
        scan_extremes(FlaggedFile::new(file, flags), metadata.clone(), roots)
            .map_err(|e| IqlebError::read(path, e))
    })
    .ok()
}

fn metadata_stats(
    metadata: &ParquetMetaData,
    input_schema: &Schema,
    normalized: &Schema,
) -> Option<FooterStats> {
    let mut seen = HashSet::new();
    if !input_schema.fields().iter().all(|f| seen.insert(f.name())) {
        return None;
    }
    let parquet_schema = metadata.file_metadata().schema_descr();
    let row_groups: Vec<&RowGroupMetaData> = metadata.row_groups().iter().collect();
    let scannable =
        usize::try_from(metadata.file_metadata().num_rows()).is_ok_and(|rows| rows <= BATCH_SIZE);
    let int96_paths: HashSet<String> = parquet_schema
        .columns()
        .iter()
        .filter(|c| c.physical_type() == PhysicalType::INT96)
        .map(|c| c.path().string())
        .collect();
    let unordered_roots =
        unordered_legacy_roots(parquet_schema, &row_groups, input_schema.fields().len());
    let mut first_leaves = vec![None; input_schema.fields().len()];
    for leaf in (0..parquet_schema.columns().len()).rev() {
        if let Some(slot) = first_leaves.get_mut(parquet_schema.get_column_root_idx(leaf)) {
            *slot = Some(leaf);
        }
    }

    let mut columns = Vec::with_capacity(normalized.fields().len().min(MAX_PREALLOCATED_COLUMNS));
    let mut candidates = Vec::new();
    let mut left_out = Vec::new();
    let mut any = false;
    for (idx, field) in input_schema.fields().iter().enumerate() {
        if scannable && unordered_roots[idx] {
            return None;
        }
        let (mut stats, mut blank) = column_stats(
            field,
            first_leaves[idx],
            input_schema,
            parquet_schema,
            &row_groups,
            normalized.field(idx).data_type(),
            scannable,
        )?;
        if unordered_roots[idx] {
            stats.min = None;
            stats.max = None;
            blank |= !scannable && !field.data_type().is_nested();
        }
        if matches!(field.data_type(), DataType::Duration(_)) && stats.min.is_none() {
            return None;
        }
        if !field.data_type().is_nested()
            && (stats.null_count.is_none() || int96_paths.contains(field.name()))
        {
            return None;
        }
        if blank {
            match first_leaves[idx] {
                Some(leaf)
                    if scan_type(field.data_type()).as_ref()
                        == Some(normalized.field(idx).data_type())
                        && parquet_schema.get_column_root_idx(leaf) == idx
                        && (normalized.field(idx).data_type() != &DataType::Utf8
                            || parquet_schema.column(leaf).physical_type()
                                == PhysicalType::BYTE_ARRAY) =>
                {
                    candidates.push((idx, idx, leaf));
                }
                _ => left_out.push(left_out_of(input_schema, idx, LeftOutReason::FooterInexact)),
            }
        }
        any |= stats.null_count.is_some() || stats.min.is_some() || stats.max.is_some();
        columns.push(stats);
    }
    any.then_some(FooterStats {
        columns,
        candidates,
        left_out,
    })
}

fn column_stats(
    field: &Field,
    first_leaf: Option<usize>,
    input_schema: &Schema,
    parquet_schema: &SchemaDescriptor,
    row_groups: &[&RowGroupMetaData],
    target: &DataType,
    scannable: bool,
) -> Option<(ColumnStats, bool)> {
    let mut stats = ColumnStats::default();
    if first_leaf.is_some_and(|leaf| builder_exceeds_budget(&parquet_schema.column(leaf))) {
        return Some((stats, false));
    }
    let converter = match first_leaf {
        Some(leaf) if !field.data_type().is_nested() => {
            StatisticsConverter::from_column_index(leaf, field, parquet_schema)
        }
        _ => StatisticsConverter::try_new(field.name(), input_schema, parquet_schema),
    };
    let Ok(converter) = converter else {
        return Some((stats, false));
    };
    let converter = converter.with_missing_null_counts_as_zero(false);

    let mut keep = vec![true; row_groups.len()];
    if let Ok(counts) = converter.row_group_null_counts(row_groups.iter().copied()) {
        if counts.null_count() == 0 {
            stats.null_count = Some(counts.iter().flatten().sum());
            if !field.data_type().is_nested() && counts.len() == keep.len() {
                for ((keep, count), group) in keep.iter_mut().zip(counts.iter()).zip(row_groups) {
                    *keep = count != u64::try_from(group.num_rows()).ok();
                }
            }
        }
    }
    let keep = BooleanArray::from(keep);

    let byte_array = first_leaf
        .is_none_or(|leaf| parquet_schema.column(leaf).physical_type() == PhysicalType::BYTE_ARRAY);
    let (min_exact, max_exact) = if target == &DataType::Utf8 && byte_array {
        (
            exactness(
                converter.row_group_is_min_value_exact(row_groups.iter().copied()),
                &keep,
            ),
            exactness(
                converter.row_group_is_max_value_exact(row_groups.iter().copied()),
                &keep,
            ),
        )
    } else {
        (Some(true), Some(true))
    };
    if scannable && (min_exact == Some(false) || max_exact == Some(false)) {
        return None;
    }
    let inexact = !scannable
        && !field.data_type().is_nested()
        && (min_exact != Some(true) || max_exact != Some(true));

    let mins = usable(
        converter.row_group_mins(row_groups.iter().copied()).ok(),
        &keep,
    )
    .filter(|_| min_exact == Some(true));
    let maxes = usable(
        converter.row_group_maxes(row_groups.iter().copied()).ok(),
        &keep,
    )
    .filter(|_| max_exact == Some(true));
    stats.min = mins
        .map(|a| source_winner(a, false))
        .and_then(|a| to_target(&a, target))
        .and_then(|a| crate::stats::extremes_of(a.as_ref()).0)
        .map(|min| positive_zero(min, target));
    stats.max = maxes
        .map(|a| source_winner(a, true))
        .and_then(|a| to_target(&a, target))
        .and_then(|a| crate::stats::extremes_of(a.as_ref()).1);

    if scannable
        && target.is_floating()
        && keep.true_count() > 0
        && (stats.min.is_none() || stats.max.is_none())
    {
        return None;
    }

    let float_gap = !scannable
        && !field.data_type().is_nested()
        && target.is_floating()
        && keep.true_count() > 0
        && (stats.min.is_none() || stats.max.is_none());
    Some((stats, inexact || float_gap))
}

fn builder_exceeds_budget(column: &ColumnDescriptor) -> bool {
    column.physical_type() == PhysicalType::FIXED_LEN_BYTE_ARRAY
        && (column.type_length().max(0) as u64).saturating_mul(BATCH_SIZE as u64)
            > process_resources().limits().1 as u64
}

fn unordered_legacy_roots(
    parquet_schema: &SchemaDescriptor,
    row_groups: &[&RowGroupMetaData],
    roots: usize,
) -> Vec<bool> {
    let mut unordered = vec![false; roots];
    for (leaf, column) in parquet_schema.columns().iter().enumerate() {
        if column.sort_order() != SortOrder::SIGNED
            && column.physical_type() != PhysicalType::BOOLEAN
            && row_groups.iter().any(|group| {
                group.column(leaf).statistics().is_some_and(|stats| {
                    stats.is_min_max_deprecated() && stats.min_bytes_opt().is_some()
                })
            })
        {
            if let Some(slot) = unordered.get_mut(parquet_schema.get_column_root_idx(leaf)) {
                *slot = true;
            }
        }
    }
    unordered
}

fn source_winner(array: ArrayRef, largest: bool) -> ArrayRef {
    match crate::stats::source_extremes(&array) {
        Some((smallest_value, largest_value)) => {
            if largest {
                largest_value
            } else {
                smallest_value
            }
        }
        None => array,
    }
}

fn positive_zero(min: String, target: &DataType) -> String {
    if matches!(target, DataType::Float32 | DataType::Float64) && min == "-0.0" {
        "0.0".to_owned()
    } else {
        min
    }
}

fn usable(values: Option<ArrayRef>, keep: &BooleanArray) -> Option<ArrayRef> {
    let values = values?;
    if values.len() != keep.len() {
        return None;
    }
    let values = filter(&values, keep).ok()?;
    (!values.is_empty() && values.null_count() == 0).then_some(values)
}

fn exactness(
    flags: Result<BooleanArray, parquet::errors::ParquetError>,
    keep: &BooleanArray,
) -> Option<bool> {
    let flags = flags.ok().filter(|flags| flags.len() == keep.len())?;
    let kept: Vec<Option<bool>> = flags
        .iter()
        .zip(keep.iter())
        .filter(|(_, keep)| *keep == Some(true))
        .map(|(flag, _)| flag)
        .collect();
    if kept.contains(&Some(false)) {
        Some(false)
    } else {
        kept.iter().all(|flag| *flag == Some(true)).then_some(true)
    }
}

fn to_target(array: &ArrayRef, target: &DataType) -> Option<ArrayRef> {
    if array.data_type() == target {
        return Some(array.clone());
    }
    if matches!(array.data_type(), DataType::Time32(_) | DataType::Time64(_)) {
        return crate::nested::time_to_text(array, Path::new("<statistics>"), "<stats>", true).ok();
    }
    if target == &DataType::Utf8 {
        if let Some(text) = super::decimal_text(array.as_ref()) {
            return Some(text);
        }
    }
    let options = CastOptions {
        safe: false,
        ..Default::default()
    };
    cast_with_options(array, target, &options).ok()
}
