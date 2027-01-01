use arrow::array::{Array, ArrayRef, AsArray, GenericListViewArray, OffsetSizeTrait};
use arrow::datatypes::DataType;
use std::sync::Arc;

const INDEX_BYTES: u128 = 8;
const JSON_ITEM_TEXT_BYTES: u128 = 16;

#[derive(Clone, Copy)]
struct Charge {
    per_item: u128,
    resident_copies: u128,
}

const CAST: Charge = Charge {
    per_item: INDEX_BYTES,
    resident_copies: 0,
};
const JSON_TEXT: Charge = Charge {
    per_item: JSON_ITEM_TEXT_BYTES,
    resident_copies: 1,
};

pub(crate) fn view_expansion_excess<'a>(
    columns: &[(&'a str, &ArrayRef)],
    limit: usize,
) -> Option<(&'a str, u128)> {
    view_expansion_excess_by_plan(columns, &[], limit)
}

pub(crate) fn view_expansion_excess_by_plan<'a>(
    cast: &[(&'a str, &ArrayRef)],
    json_text: &[(&'a str, &ArrayRef)],
    limit: usize,
) -> Option<(&'a str, u128)> {
    let mut total = 0u128;
    let mut largest: Option<(&str, u128)> = None;
    let charged = cast
        .iter()
        .map(|column| (column, CAST))
        .chain(json_text.iter().map(|column| (column, JSON_TEXT)));
    for ((name, array), charge) in charged {
        let mut seen = false;
        let bytes = charged_bytes(array, 1, &mut seen, charge);
        total = total.saturating_add(bytes);
        if seen && largest.is_none_or(|(_, most)| bytes > most) {
            largest = Some((name, bytes));
        }
    }
    largest
        .filter(|_| total > limit as u128)
        .map(|(name, _)| (name, total))
}

#[cfg(test)]
pub(crate) fn expanded_bytes(array: &ArrayRef, multiplier: u128, seen: &mut bool) -> u128 {
    charged_bytes(array, multiplier, seen, CAST)
}

fn charged_bytes(array: &ArrayRef, multiplier: u128, seen: &mut bool, charge: Charge) -> u128 {
    let buffers: usize = array
        .to_data()
        .buffers()
        .iter()
        .map(|buffer| buffer.len())
        .chain(array.nulls().map(|nulls| nulls.buffer().len()))
        .sum();
    let own = multiplier
        .saturating_sub(charge.resident_copies)
        .saturating_mul(buffers as u128);
    let (extra, child_multiplier, children) = match array.data_type() {
        DataType::ListView(_) => {
            view_expansion(array.as_list_view::<i32>(), multiplier, seen, charge)
        }
        DataType::LargeListView(_) => {
            view_expansion(array.as_list_view::<i64>(), multiplier, seen, charge)
        }
        DataType::List(_) => (0, multiplier, vec![array.as_list::<i32>().values().clone()]),
        DataType::LargeList(_) => (0, multiplier, vec![array.as_list::<i64>().values().clone()]),
        DataType::FixedSizeList(_, _) => (
            0,
            multiplier,
            vec![array.as_fixed_size_list().values().clone()],
        ),
        DataType::Struct(_) => (0, multiplier, array.as_struct().columns().to_vec()),
        DataType::Map(_, _) => (
            0,
            multiplier,
            vec![Arc::new(array.as_map().entries().clone()) as ArrayRef],
        ),
        _ => (0, multiplier, Vec::new()),
    };
    children
        .iter()
        .map(|child| charged_bytes(child, child_multiplier, seen, charge))
        .fold(own.saturating_add(extra), u128::saturating_add)
}

fn view_expansion<O: OffsetSizeTrait>(
    view: &GenericListViewArray<O>,
    multiplier: u128,
    seen: &mut bool,
    charge: Charge,
) -> (u128, u128, Vec<ArrayRef>) {
    *seen = true;
    let taken: u128 = (0..view.len())
        .filter(|&slot| view.is_valid(slot))
        .map(|slot| view.sizes()[slot].as_usize() as u128)
        .sum();
    let amplification = taken.div_ceil(view.values().len().max(1) as u128).max(1);
    (
        multiplier.saturating_mul(taken.saturating_mul(charge.per_item)),
        multiplier.saturating_mul(amplification),
        vec![view.values().clone()],
    )
}
