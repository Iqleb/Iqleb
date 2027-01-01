use super::avro_support::{record, write_avro};
use crate::common;
use apache_avro::types::Value;
use apache_avro::Codec;
use common::{convert_to, inspect, schema_of};
use iqleb_core::{ConvertOptions, OutputFormat};
use std::collections::HashMap;

fn refused_avro(name: &str, schema: &str, value: Value) -> iqleb_core::IqlebError {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    write_avro(&path, schema, [record([("v", value)])], Codec::Null);
    let output = dir.path().join("out.csv");
    let error = iqleb_core::convert(&path, &output, &ConvertOptions::default(), |_| {})
        .expect_err("out-of-range temporal value must be refused");
    assert!(!output.exists(), "{name}: destination must not be created");
    error
}

fn assert_temporal_refusal(error: iqleb_core::IqlebError, column: &str, value: &str) {
    assert_eq!(error.kind(), "temporal-out-of-range");
    let message = error.to_string();
    assert!(message.contains(&format!("'{column}'")), "{message}");
    assert!(message.contains(value), "{message}");
}

#[test]
fn avro_time_values_outside_one_day_are_refused() {
    let millis = r#"{"type":"record","name":"r","fields":[{"name":"v","type":{"type":"int","logicalType":"time-millis"}}]}"#;
    let micros = r#"{"type":"record","name":"r","fields":[{"name":"v","type":{"type":"long","logicalType":"time-micros"}}]}"#;
    for value in [-1, 86_400_000] {
        let error = refused_avro("tm.avro", millis, Value::TimeMillis(value));
        assert_temporal_refusal(error, "v", &value.to_string());
    }
    for value in [-1, 86_400_000_000] {
        let error = refused_avro("tu.avro", micros, Value::TimeMicros(value));
        assert_temporal_refusal(error, "v", &value.to_string());
    }
}

#[test]
fn avro_out_of_range_temporals_in_unions_and_arrays_are_refused() {
    let union_of = |logical: &str, base: &str| {
        format!(
            r#"{{"type":"record","name":"r","fields":[{{"name":"v","type":["null","string",{{"type":"{base}","logicalType":"{logical}"}}]}}]}}"#
        )
    };
    let wrap = |value| Value::Union(2, Box::new(value));
    let cases = [
        (
            union_of("date", "int"),
            wrap(Value::Date(2_932_897)),
            "2932897",
        ),
        (
            union_of("date", "int"),
            wrap(Value::Date(-719_163)),
            "-719163",
        ),
        (
            union_of("timestamp-millis", "long"),
            wrap(Value::TimestampMillis(253_402_300_800_000)),
            "253402300800000",
        ),
        (
            union_of("timestamp-micros", "long"),
            wrap(Value::TimestampMicros(-62_167_219_200_000_001)),
            "-62167219200000001",
        ),
        (
            union_of("time-millis", "int"),
            wrap(Value::TimeMillis(86_400_000)),
            "86400000",
        ),
    ];
    for (schema, value, shown) in cases {
        assert_temporal_refusal(refused_avro("un.avro", &schema, value), "v", shown);
    }
    let array = r#"{"type":"record","name":"r","fields":[{"name":"v","type":{"type":"array","items":{"type":"int","logicalType":"time-millis"}}}]}"#;
    let error = refused_avro(
        "arr.avro",
        array,
        Value::Array(vec![Value::TimeMillis(3_600_000), Value::TimeMillis(-5)]),
    );
    assert_temporal_refusal(error, "v", "-5");
}

#[test]
fn union_timestamp_text_matches_the_plain_column_for_every_precision() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("union-timestamps.avro");
    let schema = r#"{
      "type":"record","name":"UnionTimestamps","fields":[
        {"name":"ms_union","type":[{"type":"long","logicalType":"timestamp-millis"},"string"]},
        {"name":"ms_plain","type":{"type":"long","logicalType":"timestamp-millis"}},
        {"name":"ms_nullable","type":["null",{"type":"long","logicalType":"timestamp-millis"}]},
        {"name":"us_union","type":[{"type":"long","logicalType":"timestamp-micros"},"string"]},
        {"name":"us_plain","type":{"type":"long","logicalType":"timestamp-micros"}},
        {"name":"local_ms_union","type":[{"type":"long","logicalType":"local-timestamp-millis"},"string"]},
        {"name":"local_us_union","type":[{"type":"long","logicalType":"local-timestamp-micros"},"string"]},
        {"name":"date_union","type":[{"type":"int","logicalType":"date"},"string"]}
      ]
    }"#;
    let millis = [
        1_577_934_245_000_i64,
        1_577_934_245_678,
        -500,
        253_402_300_799_999,
    ];
    let micros = [
        1_577_934_245_000_000_i64,
        1_577_934_245_678_000,
        1_577_934_245_678_901,
        -1,
    ];
    let rows = millis.iter().zip(micros).map(|(ms, us)| {
        record([
            (
                "ms_union",
                Value::Union(0, Box::new(Value::TimestampMillis(*ms))),
            ),
            ("ms_plain", Value::TimestampMillis(*ms)),
            (
                "ms_nullable",
                Value::Union(1, Box::new(Value::TimestampMillis(*ms))),
            ),
            (
                "us_union",
                Value::Union(0, Box::new(Value::TimestampMicros(us))),
            ),
            ("us_plain", Value::TimestampMicros(us)),
            (
                "local_ms_union",
                Value::Union(0, Box::new(Value::LocalTimestampMillis(*ms))),
            ),
            (
                "local_us_union",
                Value::Union(0, Box::new(Value::LocalTimestampMicros(us))),
            ),
            ("date_union", Value::Union(0, Box::new(Value::Date(18_263)))),
        ])
    });
    write_avro(&path, schema, rows, Codec::Null);

    let types: HashMap<String, String> = schema_of(&inspect(&path)).into_iter().collect();
    assert_eq!(types["ms_plain"], types["ms_nullable"]);
    assert_ne!(types["ms_plain"], types["ms_union"]);

    let csv = std::fs::read_to_string(convert_to(&path, OutputFormat::Csv)).unwrap();
    let cells: Vec<Vec<&str>> = csv
        .lines()
        .skip(1)
        .map(|line| line.split(',').collect())
        .collect();
    for row in &cells {
        assert_eq!(row[0], row[1], "{csv}");
        assert_eq!(row[0], row[2], "{csv}");
        assert_eq!(row[0], row[5], "{csv}");
        assert_eq!(row[3], row[4], "{csv}");
        assert_eq!(row[3], row[6], "{csv}");
        assert_eq!(row[7], "2020-01-02", "{csv}");
    }
    let column = |index: usize| cells.iter().map(|row| row[index]).collect::<Vec<_>>();
    assert_eq!(
        column(0),
        [
            "2020-01-02T03:04:05",
            "2020-01-02T03:04:05.678",
            "1969-12-31T23:59:59.500",
            "9999-12-31T23:59:59.999"
        ]
    );
    assert_eq!(
        column(3),
        [
            "2020-01-02T03:04:05",
            "2020-01-02T03:04:05.678",
            "2020-01-02T03:04:05.678901",
            "1969-12-31T23:59:59.999999"
        ]
    );
}

#[test]
fn union_timestamps_inside_nested_columns_print_the_plain_text() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested-union-timestamps.avro");
    let schema = r#"{
      "type":"record","name":"NestedUnionTimestamps","fields":[
        {"name":"arr","type":{"type":"array","items":[{"type":"long","logicalType":"timestamp-millis"},"string"]}},
        {"name":"arr_us","type":{"type":"array","items":[{"type":"long","logicalType":"timestamp-micros"},"string"]}},
        {"name":"map","type":{"type":"map","values":[{"type":"long","logicalType":"timestamp-millis"},"string"]}},
        {"name":"rec","type":{"type":"record","name":"Inner","fields":[
          {"name":"u","type":[{"type":"long","logicalType":"timestamp-millis"},"string"]},
          {"name":"p","type":{"type":"long","logicalType":"timestamp-millis"}}
        ]}}
      ]
    }"#;
    let ms = |value| Value::Union(0, Box::new(Value::TimestampMillis(value)));
    let us = |value| Value::Union(0, Box::new(Value::TimestampMicros(value)));
    let row = record([
        (
            "arr",
            Value::Array(vec![ms(1_577_934_245_000), ms(1_577_934_245_678)]),
        ),
        (
            "arr_us",
            Value::Array(vec![
                us(1_577_934_245_000_000),
                us(1_577_934_245_678_000),
                us(1_577_934_245_678_901),
            ]),
        ),
        (
            "map",
            Value::Map(HashMap::from([("k".into(), ms(1_577_934_245_678))])),
        ),
        (
            "rec",
            record([
                ("u", ms(1_577_934_245_000)),
                ("p", Value::TimestampMillis(1_577_934_245_678)),
            ]),
        ),
    ]);
    write_avro(&path, schema, [row], Codec::Null);

    let jsonl = std::fs::read_to_string(convert_to(&path, OutputFormat::Jsonl)).unwrap();
    let row: serde_json::Value = serde_json::from_str(jsonl.lines().next().unwrap()).unwrap();
    assert_eq!(
        row["arr"],
        serde_json::json!(["2020-01-02T03:04:05", "2020-01-02T03:04:05.678"])
    );
    assert_eq!(
        row["arr_us"],
        serde_json::json!([
            "2020-01-02T03:04:05",
            "2020-01-02T03:04:05.678",
            "2020-01-02T03:04:05.678901"
        ])
    );
    assert_eq!(
        row["map"],
        serde_json::json!({"k": "2020-01-02T03:04:05.678"})
    );
    assert_eq!(
        row["rec"],
        serde_json::json!({"u": "2020-01-02T03:04:05", "p": "2020-01-02T03:04:05.678"})
    );

    let csv = std::fs::read_to_string(convert_to(&path, OutputFormat::Csv)).unwrap();
    assert!(
        csv.contains(r#"{""u"":""2020-01-02T03:04:05"",""p"":""2020-01-02T03:04:05.678""}"#),
        "{csv}"
    );
}
