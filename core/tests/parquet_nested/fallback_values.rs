use super::support::*;
use arrow::array::{
    ArrayRef, BinaryArray, Decimal128Array, Decimal128Builder, Float64Array, Int32Builder,
    Int64Array, MapBuilder, StringArray, StringBuilder, StructArray,
};
use arrow::buffer::NullBuffer;
use arrow::datatypes::{DataType, Field};
use iqleb_core::{inspect, OutputFormat};
use std::path::Path;
use std::sync::Arc;

#[test]
fn a_decimal_leaf_falls_back_to_json_text() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dec.parquet");
    let s = StructArray::from(vec![(
        Arc::new(Field::new("amount", DataType::Decimal128(10, 2), true)),
        cents(vec![Some(12345)]),
    )]);
    write_parquet(&path, vec![("s", Arc::new(s))]);

    let info = inspect(&path, None).unwrap();
    assert_eq!(info.columns[0].ui_type.to_string(), "string");
    let cell = info.sample[0][0].clone().expect("a value, not null");
    assert!(
        cell.contains("123.45"),
        "the decimal's digits should survive the JSON fallback, got: {cell}"
    );
}

fn cents(values: Vec<Option<i128>>) -> ArrayRef {
    Arc::new(
        Decimal128Array::from(values)
            .with_precision_and_scale(10, 2)
            .unwrap(),
    )
}

fn cents_builder() -> Decimal128Builder {
    Decimal128Builder::new()
        .with_precision_and_scale(10, 2)
        .unwrap()
}

fn struct_of(members: Vec<(&str, ArrayRef)>, valid: [bool; 4]) -> ArrayRef {
    let (fields, children): (Vec<Field>, Vec<ArrayRef>) = members
        .into_iter()
        .map(|(name, array)| (Field::new(name, array.data_type().clone(), true), array))
        .unzip();
    Arc::new(StructArray::new(
        fields.into(),
        children,
        Some(NullBuffer::from(valid.to_vec())),
    ))
}

fn write_fallback_members(path: &Path) {
    let mut prices = MapBuilder::new(None, StringBuilder::new(), cents_builder());
    prices.keys().append_value("list");
    prices.values().append_value(999);
    prices.keys().append_value("sale");
    prices.values().append_null();
    prices.append(true).unwrap();
    prices.append(true).unwrap();
    prices.append(false).unwrap();
    prices.keys().append_value("sale");
    prices.values().append_null();
    prices.append(true).unwrap();

    write_parquet(
        path,
        vec![
            (
                "item",
                struct_of(
                    vec![
                        (
                            "sku",
                            Arc::new(StringArray::from(vec![Some("A1"), None, None, None])),
                        ),
                        ("price", cents(vec![None, Some(150), None, None])),
                    ],
                    [true, true, true, false],
                ),
            ),
            ("prices", Arc::new(prices.finish())),
            (
                "blob",
                struct_of(
                    vec![
                        (
                            "raw",
                            Arc::new(BinaryArray::from_opt_vec(vec![
                                Some(&[0u8, 1][..]),
                                None,
                                Some(&[][..]),
                                None,
                            ])),
                        ),
                        ("price", cents(vec![Some(150), None, None, Some(5)])),
                    ],
                    [true, false, true, true],
                ),
            ),
            (
                "ratio",
                struct_of(
                    vec![
                        (
                            "r",
                            Arc::new(Float64Array::from(vec![
                                f64::NAN,
                                0.0,
                                f64::INFINITY,
                                f64::NEG_INFINITY,
                            ])),
                        ),
                        ("price", cents(vec![Some(150), None, None, Some(200)])),
                    ],
                    [true, false, true, true],
                ),
            ),
            (
                "control",
                struct_of(
                    vec![
                        (
                            "sku",
                            Arc::new(StringArray::from(vec![Some("A1"), None, None, Some("B2")])),
                        ),
                        (
                            "qty",
                            Arc::new(Int64Array::from(vec![None, None, Some(3), Some(4)])),
                        ),
                    ],
                    [true, false, true, true],
                ),
            ),
        ],
    );
}

#[test]
fn fallback_columns_keep_null_members_base64_binary_and_nonfinite_spellings() {
    let dir = tempfile::tempdir().unwrap();
    let parquet = dir.path().join("nested.parquet");
    write_fallback_members(&parquet);
    let expected: [(&str, [Option<&str>; 4]); 4] = [
        (
            "item",
            [
                Some(r#"{"sku":"A1","price":null}"#),
                Some(r#"{"sku":null,"price":1.50}"#),
                Some(r#"{"sku":null,"price":null}"#),
                None,
            ],
        ),
        (
            "prices",
            [
                Some(r#"{"list":9.99,"sale":null}"#),
                Some("{}"),
                None,
                Some(r#"{"sale":null}"#),
            ],
        ),
        (
            "blob",
            [
                Some(r#"{"raw":"base64:AAE=","price":1.50}"#),
                None,
                Some(r#"{"raw":"base64:","price":null}"#),
                Some(r#"{"raw":null,"price":0.05}"#),
            ],
        ),
        (
            "ratio",
            [
                Some(r#"{"r":"NaN","price":1.50}"#),
                None,
                Some(r#"{"r":"inf","price":null}"#),
                Some(r#"{"r":"-inf","price":2.00}"#),
            ],
        ),
    ];
    let control = owned(&[
        Some(r#"{"sku":"A1","qty":null}"#),
        None,
        Some(r#"{"sku":null,"qty":3}"#),
        Some(r#"{"sku":"B2","qty":4}"#),
    ]);

    for to in [
        OutputFormat::Jsonl,
        OutputFormat::Csv,
        OutputFormat::Parquet,
    ] {
        let output = converted(&parquet, to);
        for (column, cells) in &expected {
            assert_eq!(
                rendered_cells(&output, column),
                owned(cells),
                "{column} in {to:?}"
            );
        }
        if to != OutputFormat::Parquet {
            assert_eq!(rendered_cells(&output, "control"), control, "{to:?}");
        }
    }

    let info = inspect(&parquet, None).unwrap();
    for (index, (column, cells)) in expected.iter().enumerate() {
        let sampled: Vec<Option<String>> =
            info.sample.iter().map(|row| row[index].clone()).collect();
        assert_eq!(sampled, owned(cells), "{column} in inspect");
    }
}

#[test]
fn an_integer_keyed_map_with_a_decimal_value_converts_with_text_keys() {
    let dir = tempfile::tempdir().unwrap();
    let parquet = dir.path().join("int_keys.parquet");
    let mut by_year = MapBuilder::new(None, Int32Builder::new(), cents_builder());
    by_year.keys().append_value(2024);
    by_year.values().append_value(150);
    by_year.keys().append_value(-1);
    by_year.values().append_null();
    by_year.append(true).unwrap();
    by_year.append(true).unwrap();
    write_parquet(&parquet, vec![("by_year", Arc::new(by_year.finish()))]);
    let expected = owned(&[Some(r#"{"2024":1.50,"-1":null}"#), Some("{}")]);

    for to in [
        OutputFormat::Jsonl,
        OutputFormat::Csv,
        OutputFormat::Parquet,
    ] {
        let output = converted(&parquet, to);
        assert_eq!(rendered_cells(&output, "by_year"), expected, "{to:?}");
    }
    let info = inspect(&parquet, None).unwrap();
    let sampled: Vec<Option<String>> = info.sample.iter().map(|row| row[0].clone()).collect();
    assert_eq!(sampled, expected);
}
