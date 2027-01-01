use std::path::{Path, PathBuf};

use arrow::array::{
    Array, ArrayRef, AsArray, FixedSizeListArray, GenericListArray, OffsetSizeTrait, RecordBatch,
};
use arrow::datatypes::DataType;

use crate::convert::admission::MAX_BATCH_BYTES;
use crate::convert::resources::memory_share;
use crate::IqlebError;

const BATCH_CHARGE_DIVISOR: u64 = 2;

#[cfg(test)]
thread_local! {
    pub(crate) static VALUE_COSTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

const MAX_BATCH_CHARGE: u64 = i32::MAX as u64;

pub(crate) fn charge_limit_of(share: u64) -> u64 {
    (share / BATCH_CHARGE_DIVISOR).clamp(MAX_BATCH_BYTES as u64 / 2, MAX_BATCH_CHARGE)
}

pub(crate) fn batch_charge_limit() -> u64 {
    charge_limit_of(memory_share() as u64)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cost {
    Expansion,
    Total,
}

fn is_complex(data_type: &DataType) -> bool {
    matches!(
        data_type,
        DataType::Dictionary(..)
            | DataType::Struct(_)
            | DataType::List(_)
            | DataType::LargeList(_)
            | DataType::Map(..)
            | DataType::FixedSizeList(..)
    )
}

fn has_dictionary(data_type: &DataType) -> bool {
    match data_type {
        DataType::Dictionary(..) => true,
        DataType::Struct(fields) => fields.iter().any(|f| has_dictionary(f.data_type())),
        DataType::List(f)
        | DataType::LargeList(f)
        | DataType::FixedSizeList(f, _)
        | DataType::Map(f, _) => has_dictionary(f.data_type()),
        _ => false,
    }
}

fn leaf(mode: Cost, bytes: u64) -> u64 {
    if mode == Cost::Total {
        bytes
    } else {
        0
    }
}

fn flat_cost(array: &ArrayRef, start: usize, end: usize, mode: Cost) -> u64 {
    #[cfg(test)]
    VALUE_COSTS.with(|costs| costs.set(costs.get() + 1));
    let count = (end - start) as u64;
    match array.data_type() {
        DataType::Utf8 => {
            let offsets = array.as_string::<i32>().offsets();
            leaf(mode, (offsets[end] - offsets[start]) as u64 + 4 * count)
        }
        DataType::Binary => {
            let offsets = array.as_binary::<i32>().offsets();
            leaf(mode, (offsets[end] - offsets[start]) as u64 + 4 * count)
        }
        DataType::LargeUtf8 => {
            let offsets = array.as_string::<i64>().offsets();
            leaf(mode, (offsets[end] - offsets[start]) as u64 + 8 * count)
        }
        DataType::LargeBinary => {
            let offsets = array.as_binary::<i64>().offsets();
            leaf(mode, (offsets[end] - offsets[start]) as u64 + 8 * count)
        }
        DataType::Utf8View => leaf(
            mode,
            (start..end)
                .map(|row| array.as_string_view().value(row).len() as u64 + 16)
                .sum(),
        ),
        DataType::BinaryView => leaf(
            mode,
            (start..end)
                .map(|row| array.as_binary_view().value(row).len() as u64 + 16)
                .sum(),
        ),
        DataType::Boolean => leaf(mode, count.div_ceil(8)),
        data_type => match data_type.primitive_width() {
            Some(width) => leaf(mode, width as u64 * count),
            None => leaf(
                mode,
                (array.get_array_memory_size() / array.len().max(1)) as u64 * count,
            ),
        },
    }
}

enum Spans<'a> {
    Flat(&'a ArrayRef, Cost),
    Cumulative(Vec<u64>),
}

impl<'a> Spans<'a> {
    fn of(array: &'a ArrayRef, mode: Cost) -> Self {
        if !is_complex(array.data_type()) {
            return Spans::Flat(array, mode);
        }
        let mut sum = 0u64;
        let mut cumulative = vec![0u64];
        for cost in row_costs(array, mode) {
            sum += cost;
            cumulative.push(sum);
        }
        Spans::Cumulative(cumulative)
    }

    fn span(&self, start: usize, end: usize) -> u64 {
        match self {
            Spans::Flat(array, mode) => flat_cost(array, start, end, *mode),
            Spans::Cumulative(cumulative) => cumulative[end] - cumulative[start],
        }
    }
}

fn list_row_costs<O: OffsetSizeTrait>(list: &GenericListArray<O>, mode: Cost) -> Vec<u64> {
    let offsets = list.offsets();
    let base = offsets[0].as_usize();
    let values = list
        .values()
        .slice(base, offsets[list.len()].as_usize() - base);
    let child = Spans::of(&values, mode);
    let width = if mode == Cost::Total {
        std::mem::size_of::<O>() as u64
    } else {
        0
    };
    (0..list.len())
        .map(|row| {
            child.span(
                offsets[row].as_usize() - base,
                offsets[row + 1].as_usize() - base,
            ) + width
        })
        .collect()
}

pub(crate) fn row_costs(array: &ArrayRef, mode: Cost) -> Vec<u64> {
    match array.data_type() {
        DataType::Dictionary(..) => {
            let dictionary = array.as_any_dictionary();
            let values = dictionary.values();
            if values.is_empty() {
                return vec![0; array.len()];
            }
            let keys = dictionary.normalized_keys();
            let nested = is_complex(values.data_type());
            let mut seen = std::collections::HashMap::new();
            (0..array.len())
                .map(|row| {
                    if array.is_null(row) {
                        return 0;
                    }
                    if !nested {
                        return flat_cost(values, keys[row], keys[row] + 1, Cost::Total);
                    }
                    *seen
                        .entry(keys[row])
                        .or_insert_with(|| row_costs(&values.slice(keys[row], 1), Cost::Total)[0])
                })
                .collect()
        }
        DataType::Struct(_) => {
            let mut total = vec![0u64; array.len()];
            for child in array.as_struct().columns() {
                for (sum, cost) in total.iter_mut().zip(row_costs(child, mode)) {
                    *sum += cost;
                }
            }
            total
        }
        DataType::List(_) => list_row_costs(array.as_list::<i32>(), mode),
        DataType::LargeList(_) => list_row_costs(array.as_list::<i64>(), mode),
        DataType::Map(..) => {
            let map = array.as_map();
            let offsets = map.value_offsets();
            let base = offsets[0] as usize;
            let entries: ArrayRef = std::sync::Arc::new(
                map.entries()
                    .slice(base, offsets[map.len()] as usize - base),
            );
            let child = Spans::of(&entries, mode);
            (0..map.len())
                .map(|row| {
                    child.span(
                        offsets[row] as usize - base,
                        offsets[row + 1] as usize - base,
                    )
                })
                .collect()
        }
        DataType::FixedSizeList(..) => {
            let list: &FixedSizeListArray = array.as_fixed_size_list();
            let size = list.value_length() as usize;
            let child = Spans::of(list.values(), mode);
            (0..list.len())
                .map(|row| child.span(row * size, (row + 1) * size))
                .collect()
        }
        _ => (0..array.len())
            .map(|row| flat_cost(array, row, row + 1, mode))
            .collect(),
    }
}

pub(crate) fn expansion_row_costs(batch: &RecordBatch) -> Vec<u64> {
    let mut total = vec![0u64; batch.num_rows()];
    for column in batch
        .columns()
        .iter()
        .filter(|column| has_dictionary(column.data_type()))
    {
        for (sum, cost) in total.iter_mut().zip(row_costs(column, Cost::Expansion)) {
            *sum += cost;
        }
    }
    total
}

pub(crate) fn split_within_charge(costs: &[u64], limit: u64) -> Result<Vec<(usize, usize)>, u64> {
    let mut spans = Vec::new();
    let (mut start, mut sum) = (0usize, 0u64);
    for (row, &cost) in costs.iter().enumerate() {
        if cost > limit {
            return Err(cost);
        }
        if sum + cost > limit {
            spans.push((start, row - start));
            (start, sum) = (row, 0);
        }
        sum += cost;
    }
    if start < costs.len() {
        spans.push((start, costs.len() - start));
    }
    Ok(spans)
}

pub(crate) fn shrunk_batches(
    path: &Path,
    batch: RecordBatch,
    limit: u64,
) -> Result<Vec<RecordBatch>, IqlebError> {
    if batch.num_rows() == 0
        || !batch
            .columns()
            .iter()
            .any(|column| has_dictionary(column.data_type()))
    {
        return Ok(vec![batch]);
    }
    let costs = expansion_row_costs(&batch);
    match split_within_charge(&costs, limit) {
        Ok(spans) => Ok(spans
            .into_iter()
            .map(|(start, len)| batch.slice(start, len))
            .collect()),
        Err(row) => Err(crate::convert::admission::too_large(
            path,
            "a decoded dictionary row",
            usize::try_from(row).unwrap_or(usize::MAX),
            limit as usize,
        )),
    }
}

pub(crate) struct ShrunkBatches<I, F> {
    inner: I,
    path: PathBuf,
    pending: std::collections::VecDeque<RecordBatch>,
    normalize: F,
    limit: u64,
}

pub(crate) fn shrunk<I, F>(inner: I, path: &Path, normalize: F) -> ShrunkBatches<I, F> {
    ShrunkBatches {
        inner,
        path: path.to_path_buf(),
        pending: Default::default(),
        normalize,
        limit: batch_charge_limit(),
    }
}

impl<I, F> Iterator for ShrunkBatches<I, F>
where
    I: Iterator<Item = Result<RecordBatch, IqlebError>>,
    F: FnMut(RecordBatch) -> Result<RecordBatch, IqlebError>,
{
    type Item = Result<RecordBatch, IqlebError>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(batch) = self.pending.pop_front() {
                return Some((self.normalize)(batch));
            }
            match self.inner.next()? {
                Err(error) => return Some(Err(error)),
                Ok(batch) => match shrunk_batches(&self.path, batch, self.limit) {
                    Ok(parts) => self.pending = parts.into(),
                    Err(error) => return Some(Err(error)),
                },
            }
        }
    }
}
