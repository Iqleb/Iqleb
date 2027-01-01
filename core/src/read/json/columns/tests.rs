use super::*;
use arrow::array::{Array, AsArray};
use arrow::datatypes::{Field, Float64Type, Int64Type, Schema};

fn schema(fields: &[(&str, DataType)]) -> SchemaRef {
    Arc::new(Schema::new(
        fields
            .iter()
            .map(|(name, data_type)| Field::new(*name, data_type.clone(), true))
            .collect::<Vec<_>>(),
    ))
}

fn mixed() -> SchemaRef {
    schema(&[
        ("i", DataType::Int64),
        ("f", DataType::Float64),
        ("b", DataType::Boolean),
        ("s", DataType::Utf8),
    ])
}

fn arrow_decoded(schema: &SchemaRef, text: &str) -> RecordBatch {
    let mut decoder = arrow::json::ReaderBuilder::new(schema.clone())
        .with_coerce_primitive(true)
        .with_strict_mode(true)
        .build_decoder()
        .unwrap();
    assert_eq!(decoder.decode(text.as_bytes()).unwrap(), text.len());
    decoder.flush().unwrap().unwrap()
}

#[test]
fn every_scalar_decodes_as_arrows_own_reader_decodes_it() {
    let text = [
        r#"{"i":1,"f":2,"b":true,"s":"plain"}"#,
        r#"{"s":"esc \" \\ \/ \n \u00e9 \ud83d\ude00","b":false,"f":-0.0,"i":-9}"#,
        r#"{"i":9223372036854775807,"f":1e300,"s":1.50}"#,
        r#"{"i":-9223372036854775808,"f":0.1,"s":-0}"#,
        r#"{"i":null,"f":null,"b":null,"s":null}"#,
        r#"{}"#,
        r#"{"s":true}"#,
        r#"{"s":false,"f":123456789.123456789}"#,
        r#"{"s":"","f":9007199254740992}"#,
        r#"{"s":123456789012345678901234567890}"#,
        "",
    ]
    .join("\n");
    let schema = mixed();
    let batches = FlatSchema::new(&schema)
        .unwrap()
        .decode_lines(&text, 100)
        .unwrap();
    assert_eq!(batches, [arrow_decoded(&schema, &text)]);
}

#[test]
fn a_batch_holds_no_more_rows_than_asked_for() {
    let text = "{\"i\":1}\n\n{\"i\":2}\r\n{\"i\":3}\n{}\n{\"i\":5}";
    let batches = FlatSchema::new(&mixed())
        .unwrap()
        .decode_lines(text, 2)
        .unwrap();
    let rows: Vec<Vec<Option<i64>>> = batches
        .iter()
        .map(|batch| batch.column(0).as_primitive::<Int64Type>().iter().collect())
        .collect();
    assert_eq!(
        rows,
        [vec![Some(1), Some(2)], vec![Some(3), None], vec![Some(5)]]
    );
}

#[test]
fn a_missing_member_is_null_and_a_negative_zero_keeps_its_sign() {
    let batch = FlatSchema::new(&mixed())
        .unwrap()
        .decode_joined(r#"{"f":-0}{"s":"x"}"#, [8, 17])
        .unwrap();
    let floats = batch.column(1).as_primitive::<Float64Type>();
    assert!(floats.value(0).is_sign_negative() && floats.is_null(1));
    assert!(batch.column(3).is_null(0) && batch.column(3).is_valid(1));
}

#[test]
fn a_record_that_does_not_fit_the_schema_is_not_decoded() {
    let flat = FlatSchema::new(&mixed()).unwrap();
    for text in [
        r#"{"i":"1"}"#,
        r#"{"i":1.5}"#,
        r#"{"i":9223372036854775808}"#,
        r#"{"f":"1"}"#,
        r#"{"f":1e999}"#,
        r#"{"b":1}"#,
        r#"{"i":1,"i":2}"#,
        r#"{"i":1,"f":2,"i":2}"#,
        r#"{"late":1}"#,
        r#"{"s":[1]}"#,
        r#"{"s":"\ud800"}"#,
    ] {
        assert!(flat.decode_joined(text, [text.len()]).is_none(), "{text}");
        assert!(flat.decode_lines(text, 8).is_none(), "{text}");
    }
}

#[test]
fn a_record_that_ends_elsewhere_than_its_frame_is_not_decoded() {
    let flat = FlatSchema::new(&mixed()).unwrap();
    let text = r#"{"i":1}{"i":2}"#;
    assert_eq!(flat.decode_joined(text, [7, 14]).unwrap().num_rows(), 2);
    for ends in [vec![14], vec![6, 14], vec![7, 13], vec![7, 14, 14]] {
        assert!(flat.decode_joined(text, ends).is_none());
    }
}

#[test]
fn only_a_schema_of_plain_scalars_is_flat() {
    let item = Arc::new(Field::new("item", DataType::Int64, true));
    assert!(FlatSchema::new(&mixed()).is_some());
    assert!(FlatSchema::new(&schema(&[
        ("i", DataType::Int64),
        ("l", DataType::List(item)),
    ]))
    .is_none());
}

#[test]
fn a_batch_holds_no_spare_capacity() {
    let flat = FlatSchema::new(&schema(&[
        ("i", DataType::Int64),
        ("f", DataType::Float64),
        ("s", DataType::Utf8),
    ]))
    .unwrap();
    let text = "{\"i\":1,\"f\":0.5,\"s\":\"abc\"}\n".repeat(1000);
    let batches = flat.decode_lines(&text, 1000).unwrap();
    for column in batches[0].columns() {
        for buffer in column.to_data().buffers() {
            assert_eq!(buffer.capacity(), buffer.len(), "{}", column.data_type());
        }
    }
}

#[test]
fn gaps_of_any_length_are_null_wherever_they_lie() {
    let schema = mixed();
    let flat = FlatSchema::new(&schema).unwrap();
    let full = r#"{"i":7,"f":0.5,"b":true,"s":"seven"}"#;
    let sparse = r#"{"i":null,"s":"only"}"#;
    for pattern in [
        [full, "{}", "{}", full],
        ["{}", full, sparse, "{}"],
        [sparse, sparse, full, full],
        ["{}", "{}", "{}", "{}"],
    ] {
        let text = pattern.join("\n");
        let batches = flat.decode_lines(&text, 100).unwrap();
        assert_eq!(batches, [arrow_decoded(&schema, &text)], "{pattern:?}");
    }
}
