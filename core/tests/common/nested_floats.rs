use arrow::array::{
    ArrayRef, FixedSizeListArray, Float64Array, Float64Builder, LargeListArray, ListArray,
    MapBuilder, StringBuilder, StructArray,
};
use arrow::datatypes::{ArrowPrimitiveType, Field, Float16Type, Float32Type, Float64Type};
use std::sync::Arc;

pub fn half_nan() -> <Float16Type as ArrowPrimitiveType>::Native {
    <Float16Type as ArrowPrimitiveType>::Native::NAN
}

pub fn half_one() -> <Float16Type as ArrowPrimitiveType>::Native {
    <Float16Type as ArrowPrimitiveType>::Native::ONE
}

pub fn nested_columns() -> Vec<(&'static str, ArrayRef)> {
    let nan = f64::NAN;
    let list: ArrayRef = Arc::new(ListArray::from_iter_primitive::<Float64Type, _, _>(vec![
        Some(vec![Some(1.0)]),
        Some(vec![Some(nan), None]),
        Some(vec![Some(f64::INFINITY)]),
        None,
    ]));
    let large: ArrayRef = Arc::new(LargeListArray::from_iter_primitive::<Float32Type, _, _>(
        vec![
            Some(vec![Some(f32::NEG_INFINITY)]),
            None,
            Some(vec![Some(1.0)]),
            Some(vec![Some(f32::NAN)]),
        ],
    ));
    let fixed: ArrayRef = Arc::new(
        FixedSizeListArray::from_iter_primitive::<Float16Type, _, _>(
            vec![
                Some(vec![Some(half_nan()), Some(half_one())]),
                Some(vec![Some(half_one()), Some(half_one())]),
                None,
                Some(vec![Some(half_nan()), Some(half_nan())]),
            ],
            2,
        ),
    );
    let strukt: ArrayRef = Arc::new(StructArray::from(vec![(
        Arc::new(Field::new("x", arrow::datatypes::DataType::Float64, true)),
        floats(vec![Some(1.0), Some(nan), Some(f64::NEG_INFINITY), None]),
    )]));
    let mut builder = MapBuilder::new(None, StringBuilder::new(), Float64Builder::new());
    for value in [Some(1.0), Some(nan), None, Some(f64::INFINITY)] {
        builder.keys().append_value("k");
        builder.values().append_option(value);
        builder.append(true).unwrap();
    }
    let map: ArrayRef = Arc::new(builder.finish());
    vec![
        ("lst", list),
        ("large", large),
        ("fixed", fixed),
        ("st", strukt),
        ("map", map),
    ]
}

pub fn floats(values: Vec<Option<f64>>) -> ArrayRef {
    Arc::new(Float64Array::from(values))
}
