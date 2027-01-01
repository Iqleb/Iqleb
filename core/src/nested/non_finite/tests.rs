use super::cells;
use arrow::array::{
    Array, ArrayRef, Float64Array, Float64Builder, LargeListArray, ListArray, MapBuilder,
    StringBuilder, StructArray,
};
use arrow::buffer::NullBuffer;
use arrow::datatypes::{DataType, Field, Float64Type};
use std::sync::Arc;

const NAN: f64 = f64::NAN;

fn rows() -> Vec<Option<Vec<Option<f64>>>> {
    vec![
        Some(vec![Some(NAN)]),
        Some(vec![Some(1.0)]),
        Some(vec![Some(NAN), Some(f64::INFINITY)]),
        Some(vec![Some(2.0)]),
    ]
}

fn map_rows() -> ArrayRef {
    let mut builder = MapBuilder::new(None, StringBuilder::new(), Float64Builder::new());
    for values in [[NAN, NAN], [1.0, 2.0], [NAN, 3.0], [4.0, NAN]] {
        for (index, value) in values.into_iter().enumerate() {
            builder.keys().append_value(format!("k{index}"));
            builder.values().append_value(value);
        }
        builder.append(true).unwrap();
    }
    Arc::new(builder.finish())
}

#[test]
fn a_sliced_list_counts_only_the_rows_it_still_holds() {
    let list = ListArray::from_iter_primitive::<Float64Type, _, _>(rows());
    assert_eq!(cells(&list), 3);
    assert_eq!(cells(&list.slice(1, 2)), 2);
    assert_eq!(cells(&list.slice(3, 1)), 0);
}

#[test]
fn a_sliced_large_list_counts_only_the_rows_it_still_holds() {
    let list = LargeListArray::from_iter_primitive::<Float64Type, _, _>(rows());
    assert_eq!(cells(&list.slice(1, 2)), 2);
}

#[test]
fn a_sliced_map_counts_only_the_rows_it_still_holds() {
    let map = map_rows();
    assert_eq!(cells(map.as_ref()), 4);
    assert_eq!(cells(&map.slice(1, 2)), 1);
    assert_eq!(cells(&map.slice(2, 2)), 2);
}

#[test]
fn a_sliced_float_column_counts_only_the_rows_it_still_holds() {
    let floats = Float64Array::from(vec![NAN, 1.0, NAN, 2.0]);
    assert_eq!(cells(&floats.slice(1, 2)), 1);
}

fn structs(valid: Vec<bool>) -> StructArray {
    let child: ArrayRef = Arc::new(Float64Array::from(vec![NAN, NAN, NAN, 1.0]));
    StructArray::new(
        vec![Arc::new(Field::new("x", DataType::Float64, true))].into(),
        vec![child],
        Some(NullBuffer::from(valid)),
    )
}

#[test]
fn null_struct_slots_hide_the_floats_under_them() {
    let array = structs(vec![true, false, true, true]);
    assert_eq!(cells(&array), 2);
    assert_eq!(cells(&array.slice(1, 2)), 1);
}
