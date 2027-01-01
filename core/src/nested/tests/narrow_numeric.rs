use super::support::*;
use super::*;

#[test]
fn narrow_numeric_struct_fields_keep_their_values_in_both_renderers() {
    use arrow::array::{
        Float32Array, Int16Array, Int32Array, Int8Array, UInt16Array, UInt32Array, UInt64Array,
        UInt8Array,
    };

    let half = arrow::compute::cast(&Float32Array::from(vec![2.5]), &DataType::Float16).unwrap();
    let half_nan =
        arrow::compute::cast(&Float32Array::from(vec![f32::NAN]), &DataType::Float16).unwrap();
    let array: ArrayRef = Arc::new(StructArray::from(vec![
        field("i8", Arc::new(Int8Array::from(vec![-8]))),
        field("i16", Arc::new(Int16Array::from(vec![-16]))),
        field("i32", Arc::new(Int32Array::from(vec![-32]))),
        field("u8", Arc::new(UInt8Array::from(vec![8]))),
        field("u16", Arc::new(UInt16Array::from(vec![16]))),
        field("u32", Arc::new(UInt32Array::from(vec![32]))),
        field("u64", Arc::new(UInt64Array::from(vec![u64::MAX]))),
        field("f16", half),
        field("f32", Arc::new(Float32Array::from(vec![1.5]))),
        field("f16_nan", half_nan),
        field("f32_inf", Arc::new(Float32Array::from(vec![f32::INFINITY]))),
        field(
            "f32_negative_inf",
            Arc::new(Float32Array::from(vec![f32::NEG_INFINITY])),
        ),
    ]));
    let expected = serde_json::json!({
        "i8": -8, "i16": -16, "i32": -32,
        "u8": 8, "u16": 16, "u32": 32, "u64": u64::MAX,
        "f16": 2.5, "f32": 1.5,
        "f16_nan": "NaN", "f32_inf": "inf", "f32_negative_inf": "-inf",
    });

    assert_eq!(
        array_value_to_json(array.as_ref(), 0, Path::new("input.arrow"), "payload").unwrap(),
        expected
    );
    assert_eq!(rendered_directly(&array, 0), expected.to_string(),);
    let flattened = nested_to_json_string(&array, Path::new("input.arrow"), "payload").unwrap();
    let flattened = flattened.as_any().downcast_ref::<StringArray>().unwrap();
    assert_eq!(flattened.value(0), expected.to_string());
}

#[test]
fn narrow_numeric_list_elements_keep_values_and_nulls() {
    use arrow::array::Int32Builder;

    let mut list = ListBuilder::new(Int32Builder::new());
    list.values().append_value(-32);
    list.values().append_null();
    list.values().append_value(32);
    list.append(true);
    let array: ArrayRef = Arc::new(list.finish());

    assert_eq!(
        array_value_to_json(array.as_ref(), 0, Path::new("input.arrow"), "payload").unwrap(),
        serde_json::json!([-32, null, 32])
    );
    assert_eq!(rendered_directly(&array, 0), "[-32,null,32]");
}
