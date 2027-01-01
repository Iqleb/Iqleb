use super::support::*;
use arrow::array::{ArrayRef, Int64Array, StringArray, StructArray};
use arrow::buffer::NullBuffer;
use arrow::datatypes::{DataType, Field};
use iqleb_core::{inspect, OutputFormat};
use std::sync::Arc;

fn required_struct_under_null_element(leaf: ArrayRef, as_map: bool) -> ArrayRef {
    use arrow::buffer::OffsetBuffer;
    let g = Arc::new(Field::new("g", leaf.data_type().clone(), false));
    let h_field = Arc::new(Field::new(
        "h",
        DataType::Struct(vec![g.clone()].into()),
        false,
    ));
    let h = StructArray::new(vec![g].into(), vec![leaf], None);
    let element_type = DataType::Struct(vec![h_field.clone()].into());
    let element = Arc::new(StructArray::new(
        vec![h_field].into(),
        vec![Arc::new(h) as ArrayRef],
        Some(NullBuffer::from(vec![true, false])),
    )) as ArrayRef;
    let nulls = Some(NullBuffer::from(vec![true, false, true]));
    let offsets = OffsetBuffer::new(vec![0, 2, 2, 2].into());
    if as_map {
        let keys = Arc::new(StringArray::from(vec!["a", "b"])) as ArrayRef;
        let entries_fields = vec![
            Arc::new(Field::new("key", DataType::Utf8, false)),
            Arc::new(Field::new("value", element_type, true)),
        ];
        let entries = StructArray::new(entries_fields.clone().into(), vec![keys, element], None);
        let entries_field = Arc::new(Field::new(
            "entries",
            DataType::Struct(entries_fields.into()),
            false,
        ));
        Arc::new(arrow::array::MapArray::new(
            entries_field,
            offsets,
            entries,
            nulls,
            false,
        ))
    } else {
        Arc::new(arrow::array::ListArray::new(
            Arc::new(Field::new("item", element_type, true)),
            offsets,
            element,
            nulls,
        ))
    }
}

fn assert_required_struct_under_null_element_converts(
    leaf: ArrayRef,
    expected_g: serde_json::Value,
) {
    for as_map in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let parquet = dir.path().join("required.parquet");
        write_parquet(
            &parquet,
            vec![(
                "c",
                required_struct_under_null_element(leaf.clone(), as_map),
            )],
        );
        let rows: Vec<serde_json::Value> =
            std::fs::read_to_string(converted(&parquet, OutputFormat::Jsonl))
                .unwrap()
                .lines()
                .map(|line| serde_json::from_str(line).unwrap())
                .collect();
        let first = serde_json::json!({"h": {"g": expected_g}});
        let (expected_first, expected_empty) = if as_map {
            (
                serde_json::json!({"a": first, "b": null}),
                serde_json::json!({}),
            )
        } else {
            (serde_json::json!([first, null]), serde_json::json!([]))
        };
        assert_eq!(rows[0]["c"], expected_first);
        assert_eq!(rows[1]["c"], serde_json::Value::Null);
        assert_eq!(rows[2]["c"], expected_empty);
        converted(&parquet, OutputFormat::Csv);
        converted(&parquet, OutputFormat::Parquet);
        converted(&parquet, OutputFormat::Arrow);
        inspect(&parquet, None).unwrap();
    }
}

#[test]
fn a_required_int32_struct_under_a_null_element_converts() {
    assert_required_struct_under_null_element_converts(
        Arc::new(arrow::array::Int32Array::from(vec![5, 6])),
        serde_json::json!(5),
    );
}

#[test]
fn a_required_float32_struct_under_a_null_element_converts() {
    assert_required_struct_under_null_element_converts(
        Arc::new(arrow::array::Float32Array::from(vec![1.5, 2.5])),
        serde_json::json!(1.5),
    );
}

#[test]
fn a_required_large_string_struct_under_a_null_element_converts() {
    assert_required_struct_under_null_element_converts(
        Arc::new(arrow::array::LargeStringArray::from(vec!["x", "y"])),
        serde_json::json!("x"),
    );
}

#[test]
fn a_required_timestamp_second_struct_under_a_null_element_converts() {
    assert_required_struct_under_null_element_converts(
        Arc::new(arrow::array::TimestampSecondArray::from(vec![0, 1])),
        serde_json::json!("1970-01-01T00:00:00"),
    );
}

#[test]
fn a_required_int64_struct_under_a_null_element_converts() {
    assert_required_struct_under_null_element_converts(
        Arc::new(Int64Array::from(vec![5, 6])),
        serde_json::json!(5),
    );
}
