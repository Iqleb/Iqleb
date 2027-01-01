use crate::avro_support::{record, write_avro};
use crate::common;

use apache_avro::types::Value;
use apache_avro::Codec;
use arrow::array::{Array, BinaryArray, Int64Array, ListArray, StringArray, StructArray};
use arrow::datatypes::DataType;
use common::arrow_fixtures::parquet_batch;
use common::{convert_to, inspect, schema_of};
use iqleb_core::OutputFormat;
use std::collections::HashMap;
use std::path::Path;

fn empty_fixed() -> Value {
    Value::Fixed(0, Vec::new())
}

fn assert_empty_binary(array: &dyn Array, expected_nulls: &[bool]) {
    assert_eq!(array.data_type(), &DataType::Binary);
    let array = array.as_any().downcast_ref::<BinaryArray>().unwrap();
    assert_eq!(array.len(), expected_nulls.len());
    for (index, is_null) in expected_nulls.iter().enumerate() {
        assert_eq!(array.is_null(index), *is_null);
        if !is_null {
            assert!(array.value(index).is_empty());
        }
    }
}

fn assert_every_output_converts(input: &Path) {
    for output in OutputFormat::ALL {
        if matches!(
            output,
            OutputFormat::Parquet
                | OutputFormat::Arrow
                | OutputFormat::Csv
                | OutputFormat::Tsv
                | OutputFormat::Psv
                | OutputFormat::DelimitedText
                | OutputFormat::Json
                | OutputFormat::Jsonl
                | OutputFormat::Xlsx
                | OutputFormat::Ods
        ) {
            convert_to(input, output);
        }
    }
}

const ALONE: &str = r#"{"type":"record","name":"r","fields":[
    {"name":"fx","type":{"type":"fixed","name":"F","size":0}}]}"#;

#[test]
fn a_zero_size_fixed_column_alone_converts_to_parquet_as_empty_binary() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("fx0.avro");
    write_avro(
        &input,
        ALONE,
        (0..3).map(|_| record(vec![("fx", empty_fixed())])),
        Codec::Null,
    );

    assert_eq!(
        schema_of(&inspect(&input)),
        [("fx".to_string(), "binary".to_string())]
    );
    let batch = parquet_batch(&convert_to(&input, OutputFormat::Parquet));
    assert_eq!(batch.num_rows(), 3);
    assert_empty_binary(batch.column(0), &[false; 3]);
    assert_every_output_converts(&input);
}

#[test]
fn a_zero_size_fixed_column_next_to_other_columns_keeps_them_intact() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("mixed.avro");
    write_avro(
        &input,
        r#"{"type":"record","name":"r","fields":[
            {"name":"id","type":"int"},
            {"name":"fx","type":{"type":"fixed","name":"F","size":0}},
            {"name":"two","type":{"type":"fixed","name":"G","size":2}},
            {"name":"name","type":"string"}]}"#,
        (0..4).map(|i| {
            record(vec![
                ("id", Value::Int(i)),
                ("fx", empty_fixed()),
                ("two", Value::Fixed(2, vec![i as u8, 7])),
                ("name", Value::String(format!("n{i}"))),
            ])
        }),
        Codec::Null,
    );

    let batch = parquet_batch(&convert_to(&input, OutputFormat::Parquet));
    let ids = batch
        .column(0)
        .as_any()
        .downcast_ref::<Int64Array>()
        .unwrap();
    assert_eq!(ids.values(), &[0, 1, 2, 3]);
    assert_empty_binary(batch.column(1), &[false; 4]);
    assert_eq!(batch.column(2).data_type(), &DataType::FixedSizeBinary(2));
    let names = batch
        .column(3)
        .as_any()
        .downcast_ref::<StringArray>()
        .unwrap();
    assert_eq!(names.value(3), "n3");
    assert_every_output_converts(&input);
}

#[test]
fn a_nullable_zero_size_fixed_column_keeps_its_nulls() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("nullable.avro");
    write_avro(
        &input,
        r#"{"type":"record","name":"r","fields":[
            {"name":"fx","type":["null",{"type":"fixed","name":"F","size":0}]}]}"#,
        vec![
            record(vec![("fx", Value::Union(0, Box::new(Value::Null)))]),
            record(vec![("fx", Value::Union(1, Box::new(empty_fixed())))]),
            record(vec![("fx", Value::Union(0, Box::new(Value::Null)))]),
        ],
        Codec::Null,
    );

    let batch = parquet_batch(&convert_to(&input, OutputFormat::Parquet));
    assert_empty_binary(batch.column(0), &[true, false, true]);
    assert_every_output_converts(&input);
}

#[test]
fn zero_size_fixed_nested_in_lists_records_and_maps_converts_to_parquet() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("nested.avro");
    write_avro(
        &input,
        r#"{"type":"record","name":"r","fields":[
            {"name":"items","type":{"type":"array","items":{"type":"fixed","name":"F","size":0}}},
            {"name":"inner","type":{"type":"record","name":"I","fields":[
                {"name":"fx","type":"F"}]}},
            {"name":"by_name","type":{"type":"map","values":"F"}}]}"#,
        (0..2).map(|_| {
            record(vec![
                ("items", Value::Array(vec![empty_fixed(), empty_fixed()])),
                ("inner", record(vec![("fx", empty_fixed())])),
                (
                    "by_name",
                    Value::Map(HashMap::from([("a".to_string(), empty_fixed())])),
                ),
            ])
        }),
        Codec::Null,
    );

    let batch = parquet_batch(&convert_to(&input, OutputFormat::Parquet));
    assert_eq!(batch.num_rows(), 2);
    let items = batch
        .column(0)
        .as_any()
        .downcast_ref::<ListArray>()
        .unwrap();
    assert_eq!(items.values().data_type(), &DataType::Binary);
    assert_eq!(items.values().len(), 4);
    let inner = batch
        .column(1)
        .as_any()
        .downcast_ref::<StructArray>()
        .unwrap();
    assert_empty_binary(inner.column(0), &[false; 2]);
    assert!(batch
        .schema()
        .field(2)
        .data_type()
        .to_string()
        .contains("Binary"));
    assert!(!batch
        .schema()
        .field(2)
        .data_type()
        .to_string()
        .contains("FixedSizeBinary"));
    assert_every_output_converts(&input);
}
