use arrow::array::{Array, ArrayRef, AsArray, GenericListViewArray, OffsetSizeTrait, RunArray};
use arrow::buffer::OffsetBuffer;
use arrow::datatypes::{
    ArrowNativeType, DataType, Int16Type, Int32Type, Int64Type, RunEndIndexType,
};
use std::num::Saturating;

type Bytes = Saturating<u128>;

fn add_bytes(total: Bytes, bytes: Bytes) -> Bytes {
    Saturating(total.0.saturating_add(bytes.0))
}

const INDEX_BYTES: u128 = 8;
const OFFSET_BYTES: u128 = 4;
const TEXT_BYTES: u128 = 44;

pub(crate) fn run_end_row_bytes(values: &DataType) -> u128 {
    (Saturating(INDEX_BYTES) + value_row_bytes(values)).0
}

fn value_row_bytes(data_type: &DataType) -> Bytes {
    Saturating(match data_type {
        DataType::Null => OFFSET_BYTES,
        DataType::Boolean => 2,
        DataType::Int8 | DataType::UInt8 => 9,
        DataType::Int16 | DataType::UInt16 | DataType::Float16 => 10,
        DataType::Int32 | DataType::UInt32 | DataType::Float32 => 12,
        DataType::Int64 | DataType::UInt64 | DataType::Float64 | DataType::Timestamp(_, _) => 16,
        DataType::Date64 => 20,
        DataType::Time32(_) => TEXT_BYTES + 4,
        DataType::Time64(_) | DataType::Duration(_) => TEXT_BYTES + 8,
        DataType::Interval(_) | DataType::Decimal128(_, _) => TEXT_BYTES + 16,
        DataType::Decimal256(_, _) => TEXT_BYTES + 32,
        DataType::FixedSizeBinary(width) => 2 * u128::from(*width as u32) + OFFSET_BYTES,
        DataType::Utf8 | DataType::Binary => OFFSET_BYTES,
        DataType::LargeUtf8 | DataType::LargeBinary => 8 + OFFSET_BYTES,
        DataType::Utf8View | DataType::BinaryView => 16 + OFFSET_BYTES,
        DataType::Struct(fields) => {
            return fields
                .iter()
                .map(|field| value_row_bytes(field.data_type()))
                .fold(Saturating(0), add_bytes)
        }
        DataType::List(_) | DataType::Map(_, _) => OFFSET_BYTES,
        DataType::LargeList(_) => 8 + OFFSET_BYTES,
        DataType::FixedSizeList(_, _) => OFFSET_BYTES,
        _ => INDEX_BYTES,
    })
}

pub(crate) fn run_end_excess<'a>(
    columns: &[(&'a str, &ArrayRef)],
    limit: usize,
) -> Option<(&'a str, u128)> {
    let mut total = Saturating(0u128);
    let mut largest: Option<(&str, Bytes)> = None;
    for (name, array) in columns {
        let bytes = run_end_bytes(array, Saturating(1));
        total += bytes;
        if bytes.0 > 0 && largest.is_none_or(|(_, most)| bytes > most) {
            largest = Some((name, bytes));
        }
    }
    largest
        .filter(|_| total.0 > limit as u128)
        .map(|(name, _)| (name, total.0))
}

pub(crate) fn run_end_bytes(array: &ArrayRef, mut multiplier: Bytes) -> Bytes {
    let own = match array.data_type() {
        DataType::RunEndEncoded(ends, _) => match ends.data_type() {
            DataType::Int16 => run_bytes(array.as_run::<Int16Type>()),
            DataType::Int32 => run_bytes(array.as_run::<Int32Type>()),
            DataType::Int64 => run_bytes(array.as_run::<Int64Type>()),
            _ => Saturating(0),
        },
        _ => Saturating(0),
    };
    let children = match array.data_type() {
        DataType::Struct(_) => array.as_struct().columns().to_vec(),
        DataType::List(_) => Vec::from([array.as_list::<i32>().values().clone()]),
        DataType::LargeList(_) => Vec::from([array.as_list::<i64>().values().clone()]),
        DataType::FixedSizeList(_, _) => Vec::from([array.as_fixed_size_list().values().clone()]),
        DataType::Map(_, _) => {
            Vec::from([std::sync::Arc::new(array.as_map().entries().clone()) as ArrayRef])
        }
        DataType::ListView(_) => {
            let view = array.as_list_view::<i32>();
            multiplier *= amplification(view);
            Vec::from([view.values().clone()])
        }
        DataType::LargeListView(_) => {
            let view = array.as_list_view::<i64>();
            multiplier *= amplification(view);
            Vec::from([view.values().clone()])
        }
        _ => Vec::new(),
    };
    children
        .iter()
        .map(|child| run_end_bytes(child, multiplier))
        .fold(multiplier * own, |sum, bytes| sum + bytes)
}

type Weights<'a> = &'a dyn Fn() -> Box<dyn Iterator<Item = u64> + 'a>;

fn run_bytes<K: RunEndIndexType>(run: &RunArray<K>) -> Bytes {
    let values = run.values_slice();
    let fixed = Saturating(run.len() as u128) * Saturating(run_end_row_bytes(values.data_type()));
    let ends = run.run_ends().values();
    let (start, offset, end) = (
        run.get_start_physical_index(),
        run.offset(),
        run.offset() + run.len(),
    );
    let weights = || -> Box<dyn Iterator<Item = u64>> {
        Box::new((0..values.len()).map(move |slot| {
            let physical = start + slot;
            let upper = ends[physical].as_usize().min(end);
            let lower = match physical {
                0 => offset,
                _ => ends[physical - 1].as_usize().max(offset),
            };
            (upper - lower) as u64
        }))
    };
    fixed + content_bytes(&values, &weights)
}

fn content_bytes(array: &ArrayRef, weights: Weights) -> Bytes {
    match array.data_type() {
        DataType::Utf8 => text_bytes(array.as_string::<i32>().offsets(), weights, 1),
        DataType::Binary => text_bytes(array.as_binary::<i32>().offsets(), weights, 1),
        DataType::LargeUtf8 => text_bytes(array.as_string::<i64>().offsets(), weights, 2),
        DataType::LargeBinary => text_bytes(array.as_binary::<i64>().offsets(), weights, 2),
        DataType::Utf8View => view_bytes(array.as_string_view().views().iter(), weights),
        DataType::BinaryView => view_bytes(array.as_binary_view().views().iter(), weights),
        DataType::Struct(_) => array
            .as_struct()
            .columns()
            .iter()
            .map(|column| content_bytes(column, weights))
            .fold(Saturating(0), add_bytes),
        DataType::List(_) => {
            let list = array.as_list::<i32>();
            list_bytes(list.offsets(), list.values(), weights)
        }
        DataType::LargeList(_) => {
            let list = array.as_list::<i64>();
            list_bytes(list.offsets(), list.values(), weights)
        }
        DataType::Map(_, _) => {
            let map = array.as_map();
            let entries: ArrayRef = std::sync::Arc::new(map.entries().clone());
            list_bytes(map.offsets(), &entries, weights)
        }
        DataType::FixedSizeList(_, size) => {
            let list = array.as_fixed_size_list();
            let size = *size as usize;
            let taken = weights()
                .map(|weight| Saturating(u128::from(weight)))
                .fold(Saturating(0), add_bytes)
                * Saturating(size as u128);
            let child = || -> Box<dyn Iterator<Item = u64>> {
                Box::new(weights().flat_map(move |weight| (0..size).map(move |_| weight)))
            };
            taken * value_row_bytes(list.values().data_type())
                + content_bytes(list.values(), &child)
        }
        _ => Saturating(0),
    }
}

fn text_bytes<O: OffsetSizeTrait>(
    offsets: &OffsetBuffer<O>,
    weights: Weights,
    copies: u128,
) -> Bytes {
    offsets
        .lengths()
        .zip(weights())
        .map(|(length, weight)| Saturating(u128::from(weight)) * Saturating(length as u128))
        .fold(Saturating(0), add_bytes)
        * Saturating(copies)
}

fn view_bytes<'a>(views: impl Iterator<Item = &'a u128>, weights: Weights) -> Bytes {
    views
        .zip(weights())
        .map(|(view, weight)| Saturating(u128::from(weight)) * Saturating(u128::from(*view as u32)))
        .fold(Saturating(0), add_bytes)
        * Saturating(2)
}

fn list_bytes<O: OffsetSizeTrait>(
    offsets: &OffsetBuffer<O>,
    values: &ArrayRef,
    weights: Weights,
) -> Bytes {
    let taken = offsets
        .lengths()
        .zip(weights())
        .map(|(length, weight)| Saturating(u128::from(weight)) * Saturating(length as u128))
        .fold(Saturating(0), add_bytes);
    let child = || -> Box<dyn Iterator<Item = u64>> {
        Box::new(
            offsets
                .lengths()
                .zip(weights())
                .flat_map(|(length, weight)| (0..length).map(move |_| weight)),
        )
    };
    taken * value_row_bytes(values.data_type()) + content_bytes(values, &child)
}

fn amplification<O: OffsetSizeTrait>(view: &GenericListViewArray<O>) -> Bytes {
    let taken: u128 = (0..view.len())
        .filter(|&slot| view.is_valid(slot))
        .map(|slot| view.sizes()[slot].as_usize() as u128)
        .sum();
    Saturating(taken.div_ceil(view.values().len().max(1) as u128).max(1))
}
