use arrow::array::{Array, AsArray, GenericListArray, OffsetSizeTrait, StructArray};
use arrow::datatypes::{DataType, Float16Type, Float32Type, Float64Type, Schema};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use super::is_nested;
use crate::note::columns::counted_columns_note;
use crate::read::dimensions::counted;
use crate::{Note, NoteKind};

fn exact_cells(array: &dyn Array) -> u64 {
    match array.data_type() {
        DataType::Float64 => array
            .as_primitive::<Float64Type>()
            .iter()
            .flatten()
            .filter(|v| !v.is_finite())
            .count() as u64,
        DataType::Float32 => array
            .as_primitive::<Float32Type>()
            .iter()
            .flatten()
            .filter(|v| !v.is_finite())
            .count() as u64,
        DataType::Float16 => array
            .as_primitive::<Float16Type>()
            .iter()
            .flatten()
            .filter(|v| !v.is_finite())
            .count() as u64,
        DataType::List(_) => list_cells(array.as_list::<i32>()),
        DataType::LargeList(_) => list_cells(array.as_list::<i64>()),
        DataType::FixedSizeList(_, _) => array
            .as_fixed_size_list()
            .iter()
            .flatten()
            .map(|row| exact_cells(&row))
            .sum(),
        DataType::Struct(_) => struct_cells(array.as_struct()),
        DataType::Map(_, _) => {
            let map = array.as_map();
            (0..map.len())
                .filter(|&row| map.is_valid(row))
                .map(|row| struct_cells(&map.value(row)))
                .sum()
        }
        _ => 0,
    }
}

fn leaf_non_finite(array: &dyn Array) -> u64 {
    match array.data_type() {
        DataType::Float64 => array
            .as_primitive::<Float64Type>()
            .values()
            .iter()
            .filter(|v| !v.is_finite())
            .count() as u64,
        DataType::Float32 => array
            .as_primitive::<Float32Type>()
            .values()
            .iter()
            .filter(|v| !v.is_finite())
            .count() as u64,
        DataType::Float16 => array
            .as_primitive::<Float16Type>()
            .values()
            .iter()
            .filter(|v| !v.is_finite())
            .count() as u64,
        DataType::List(_) => leaf_non_finite(array.as_list::<i32>().values().as_ref()),
        DataType::LargeList(_) => leaf_non_finite(array.as_list::<i64>().values().as_ref()),
        DataType::FixedSizeList(_, _) => {
            leaf_non_finite(array.as_fixed_size_list().values().as_ref())
        }
        DataType::Struct(_) => array
            .as_struct()
            .columns()
            .iter()
            .map(|column| leaf_non_finite(column.as_ref()))
            .sum(),
        DataType::Map(_, _) => leaf_non_finite(array.as_map().entries()),
        _ => 0,
    }
}

pub(crate) fn cells(array: &dyn Array) -> u64 {
    let is_float = matches!(
        array.data_type(),
        DataType::Float16 | DataType::Float32 | DataType::Float64
    );
    if is_float || leaf_non_finite(array) > 0 {
        exact_cells(array)
    } else {
        0
    }
}

fn list_cells<O: OffsetSizeTrait>(list: &GenericListArray<O>) -> u64 {
    match list.nulls() {
        None => {
            let offsets = list.value_offsets();
            let start = offsets[0].as_usize();
            let end = offsets[offsets.len() - 1].as_usize();
            exact_cells(&list.values().slice(start, end - start))
        }
        Some(_) => list.iter().flatten().map(|row| exact_cells(&row)).sum(),
    }
}

fn struct_cells(array: &StructArray) -> u64 {
    if array.null_count() == 0 {
        return array
            .columns()
            .iter()
            .map(|column| exact_cells(column.as_ref()))
            .sum();
    }
    (0..array.len())
        .filter(|&row| array.is_valid(row))
        .map(|row| {
            array
                .columns()
                .iter()
                .map(|column| exact_cells(&column.slice(row, 1)))
                .sum::<u64>()
        })
        .sum()
}

pub(crate) fn note(affected: Vec<(String, u64)>, place: &str, reason: &str) -> Option<Note> {
    counted_columns_note(affected, NoteKind::NonFiniteAsText, |total, listed| {
        format!(
            "Wrote {}{place} as the text \"NaN\", \"inf\" or \"-inf\" in {listed} — {reason}.",
            counted(total, "NaN or infinite float")
        )
    })
}

#[derive(Default)]
pub(crate) struct ColumnTally {
    columns: Vec<String>,
    counts: Arc<[AtomicU64]>,
}

impl ColumnTally {
    pub(crate) fn new(schema: &Schema) -> Self {
        let columns: Vec<String> = schema
            .fields()
            .iter()
            .map(|field| field.name().clone())
            .collect();
        let counts = columns.iter().map(|_| AtomicU64::new(0)).collect();
        Self { columns, counts }
    }

    pub(crate) fn counter(&self) -> Arc<[AtomicU64]> {
        self.counts.clone()
    }

    pub(crate) fn affected(&self) -> Vec<(String, u64)> {
        self.columns
            .iter()
            .zip(self.counts.iter())
            .map(|(column, count)| (column.clone(), count.load(Ordering::Relaxed)))
            .filter(|(_, count)| *count > 0)
            .collect()
    }
}

pub(crate) fn tally_nested(counts: &[AtomicU64], batch: &arrow::array::RecordBatch) {
    for (count, array) in counts.iter().zip(batch.columns()) {
        if is_nested(array.data_type()) {
            count.fetch_add(cells(array.as_ref()), Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests;
