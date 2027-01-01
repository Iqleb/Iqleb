use super::*;

#[test]
fn the_compatibility_fallback_renders_leaves_the_value_renderer_has_no_mapping_for() {
    use arrow::array::Decimal128Array;

    let amounts = Arc::new(
        Decimal128Array::from(vec![Some(12_345i128), None])
            .with_precision_and_scale(10, 2)
            .unwrap(),
    ) as ArrayRef;
    let array: ArrayRef = Arc::new(StructArray::new(
        vec![Field::new("amount", DataType::Decimal128(10, 2), true)].into(),
        vec![amounts],
        Some(arrow::buffer::NullBuffer::from(vec![true, false])),
    ));

    let cells = nested_to_json_string(&array, Path::new("input.parquet"), "payload").unwrap();
    let cells = cells.as_any().downcast_ref::<StringArray>().unwrap();
    assert_eq!(cells.value(0), r#"{"amount":123.45}"#);
    assert!(cells.is_null(1));
}

#[test]
fn the_compatibility_fallback_keeps_decimal_digits_a_float_round_trip_would_lose() {
    use arrow::array::Decimal128Array;

    let amounts = Arc::new(
        Decimal128Array::from(vec![
            Some(123_456_789_012_345_678_901i128),
            Some(90_071_992_547_409_930_000i128),
            Some(125_000i128),
        ])
        .with_precision_and_scale(38, 4)
        .unwrap(),
    ) as ArrayRef;
    let array: ArrayRef = Arc::new(StructArray::new(
        vec![Field::new("unit_price", DataType::Decimal128(38, 4), true)].into(),
        vec![amounts],
        None,
    ));

    let cells = nested_to_json_string(&array, Path::new("input.parquet"), "payload").unwrap();
    let cells = cells.as_any().downcast_ref::<StringArray>().unwrap();
    assert_eq!(cells.value(0), r#"{"unit_price":12345678901234567.8901}"#);
    assert_eq!(cells.value(1), r#"{"unit_price":9007199254740993.0000}"#);
    assert_eq!(cells.value(2), r#"{"unit_price":12.5000}"#);
}
