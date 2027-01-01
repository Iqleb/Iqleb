use arrow::array::{ArrayRef, AsArray};
use arrow::compute::cast;
use arrow::datatypes::{
    DataType, Decimal128Type, Decimal256Type, Decimal32Type, Decimal64Type, Int64Type,
};

pub(crate) fn source_extremes(array: &ArrayRef) -> Option<(ArrayRef, ArrayRef)> {
    let (lo, hi) = match array.data_type() {
        DataType::Decimal32(..) => index_bounds(array.as_primitive::<Decimal32Type>().values()),
        DataType::Decimal64(..) => index_bounds(array.as_primitive::<Decimal64Type>().values()),
        DataType::Decimal128(..) => index_bounds(array.as_primitive::<Decimal128Type>().values()),
        DataType::Decimal256(..) => index_bounds(array.as_primitive::<Decimal256Type>().values()),
        DataType::Duration(_) => {
            let ticks = cast(array, &DataType::Int64).ok()?;
            index_bounds(ticks.as_primitive::<Int64Type>().values())
        }
        _ => None,
    }?;
    Some((array.slice(lo, 1), array.slice(hi, 1)))
}

fn index_bounds<T: Ord>(values: &[T]) -> Option<(usize, usize)> {
    let lo = (0..values.len()).min_by(|&a, &b| values[a].cmp(&values[b]))?;
    let hi = (0..values.len()).max_by(|&a, &b| values[a].cmp(&values[b]))?;
    Some((lo, hi))
}
