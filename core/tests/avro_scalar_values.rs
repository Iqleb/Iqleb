use super::avro_support::{
    append_avro_bytes, append_avro_long, csv_cells, record, record_schema, write_avro,
    write_raw_ocf, write_raw_ocf_with_codec, SCALAR_SCHEMA,
};
use crate::common;
use crate::common::options::options_for;
use apache_avro::types::Value;
use apache_avro::Codec;
use common::{convert_to, inspect, schema_of};
use iqleb_core::OutputFormat;

#[test]
fn every_tabular_output_accepts_avro_input() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("matrix.avro");
    write_raw_ocf(
        &path,
        r#"{"type":"record","name":"Manual","fields":[{"name":"id","type":"long"},{"name":"name","type":"string"}]}"#,
        1,
        b"\x0e\x0cmanual",
    );

    for output in &OutputFormat::ALL[..7] {
        let converted = convert_to(&path, *output);
        let info = iqleb_core::inspect(&converted, None)
            .unwrap_or_else(|error| panic!("{output:?} output should re-read: {error}"));
        assert_eq!(info.columns.len(), 2, "{output:?}");
        assert_eq!(info.sample[0][0].as_deref(), Some("7"), "{output:?}");
    }
}

#[test]
fn six_scalar_types_and_nulls_normalize_and_convert() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("scalars.avro");
    write_avro(
        &path,
        SCALAR_SCHEMA,
        [
            record([
                ("id", Value::Long(1)),
                ("score", Value::Union(1, Box::new(Value::Double(19.5)))),
                ("name", Value::String("Amina".into())),
                ("active", Value::Boolean(true)),
                ("joined", Value::Date(19_737)),
                ("seen", Value::TimestampMicros(1_705_314_600_000_000)),
            ]),
            record([
                ("id", Value::Long(2)),
                ("score", Value::Union(0, Box::new(Value::Null))),
                ("name", Value::String("Omar".into())),
                ("active", Value::Boolean(false)),
                ("joined", Value::Date(19_509)),
                ("seen", Value::TimestampMicros(1_685_577_601_000_000)),
            ]),
        ],
        Codec::Null,
    );

    let info = inspect(&path);
    assert_eq!(
        schema_of(&info),
        vec![
            ("id".into(), "integer".into()),
            ("score".into(), "float".into()),
            ("name".into(), "string".into()),
            ("active".into(), "boolean".into()),
            ("joined".into(), "date".into()),
            ("seen".into(), "timestamp".into()),
        ]
    );
    assert_eq!(info.sample[0][0].as_deref(), Some("1"));
    assert_eq!(info.sample[1][1], None);

    let jsonl = convert_to(&path, OutputFormat::Jsonl);
    let rows: Vec<serde_json::Value> = std::fs::read_to_string(jsonl)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(rows[0]["id"], serde_json::json!(1));
    assert_eq!(rows[0]["name"], serde_json::json!("Amina"));
    assert_eq!(rows[0]["joined"], serde_json::json!("2024-01-15"));
    assert_eq!(rows[0]["seen"], serde_json::json!("2024-01-15T10:30:00"));
    assert!(rows[1]["score"].is_null());
}

#[test]
fn nullable_union_order_does_not_change_the_column_type() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nullable-orders.avro");
    let schema = r#"
    {
      "type": "record",
      "name": "NullableOrders",
      "fields": [
        {"name": "null_first", "type": ["null", "long"]},
        {"name": "null_last", "type": ["string", "null"]}
      ]
    }
    "#;
    write_avro(
        &path,
        schema,
        [
            record([
                ("null_first", Value::Union(1, Box::new(Value::Long(9)))),
                (
                    "null_last",
                    Value::Union(0, Box::new(Value::String("nine".into()))),
                ),
            ]),
            record([
                ("null_first", Value::Union(0, Box::new(Value::Null))),
                ("null_last", Value::Union(1, Box::new(Value::Null))),
            ]),
        ],
        Codec::Null,
    );

    let info = inspect(&path);
    assert_eq!(
        schema_of(&info),
        vec![
            ("null_first".into(), "integer".into()),
            ("null_last".into(), "string".into()),
        ]
    );
    assert_eq!(info.sample[0][0].as_deref(), Some("9"));
    assert_eq!(info.sample[0][1].as_deref(), Some("nine"));
    assert_eq!(info.sample[1], vec![None, None]);
}

#[test]
fn narrow_numbers_and_timestamp_units_normalize() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("numeric-units.avro");
    let schema = r#"
    {
      "type": "record",
      "name": "NumericUnits",
      "fields": [
        {"name": "small", "type": "int"},
        {"name": "narrow", "type": "float"},
        {"name": "millis", "type": {"type": "long", "logicalType": "timestamp-millis"}},
        {"name": "micros", "type": {"type": "long", "logicalType": "timestamp-micros"}},
        {"name": "nanos", "type": {"type": "long", "logicalType": "timestamp-nanos"}}
      ]
    }
    "#;
    write_avro(
        &path,
        schema,
        [record([
            ("small", Value::Int(7)),
            ("narrow", Value::Float(1.5)),
            ("millis", Value::TimestampMillis(1_704_067_200_123)),
            ("micros", Value::TimestampMicros(1_704_067_200_123_000)),
            ("nanos", Value::TimestampNanos(1_704_067_200_123_000_000)),
        ])],
        Codec::Null,
    );

    let info = inspect(&path);
    assert_eq!(
        schema_of(&info),
        vec![
            ("small".into(), "integer".into()),
            ("narrow".into(), "float".into()),
            ("millis".into(), "timestamp".into()),
            ("micros".into(), "timestamp".into()),
            ("nanos".into(), "timestamp".into()),
        ]
    );

    let jsonl = convert_to(&path, OutputFormat::Jsonl);
    let row: serde_json::Value =
        serde_json::from_str(std::fs::read_to_string(jsonl).unwrap().trim()).unwrap();
    assert_eq!(row["small"], serde_json::json!(7));
    assert_eq!(row["narrow"], serde_json::json!(1.5));
    for field in ["millis", "micros", "nanos"] {
        assert_eq!(row[field], serde_json::json!("2024-01-01T00:00:00.123"));
    }
}

const LOGICAL_SCHEMA: &str = r#"
{
  "type": "record",
  "name": "LogicalRow",
  "fields": [
    {"name": "amount", "type": {"type": "bytes", "logicalType": "decimal", "precision": 9, "scale": 2}},
    {"name": "at", "type": {"type": "int", "logicalType": "time-millis"}},
    {"name": "color", "type": {"type": "enum", "name": "Color", "symbols": ["red", "blue"]}},
    {"name": "blob", "type": "bytes"},
    {"name": "fixed_amount", "type": {"type": "fixed", "name": "Amount", "size": 4, "logicalType": "decimal", "precision": 9, "scale": 2}}
  ]
}
"#;

#[test]
fn logical_values_keep_their_text_fallbacks_and_binary_uses_base64() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("logical.avro");
    write_avro(
        &path,
        LOGICAL_SCHEMA,
        [record([
            (
                "amount",
                Value::Decimal(apache_avro::Decimal::from(vec![0x30, 0x39])),
            ),
            ("at", Value::TimeMillis(3_723_004)),
            ("color", Value::Enum(1, "blue".into())),
            ("blob", Value::Bytes(b"hello".to_vec())),
            (
                "fixed_amount",
                Value::Decimal(apache_avro::Decimal::from(vec![0x00, 0x00, 0x30, 0x39])),
            ),
        ])],
        Codec::Null,
    );

    let info = inspect(&path);
    assert_eq!(
        schema_of(&info),
        vec![
            ("amount".into(), "string".into()),
            ("at".into(), "string".into()),
            ("color".into(), "string".into()),
            ("blob".into(), "binary".into()),
            ("fixed_amount".into(), "string".into()),
        ]
    );
    assert_eq!(info.sample[0][0].as_deref(), Some("123.45"));
    assert_eq!(info.sample[0][1].as_deref(), Some("01:02:03.004"));
    assert_eq!(info.sample[0][2].as_deref(), Some("blue"));
    assert_eq!(info.sample[0][3].as_deref(), Some("base64:aGVsbG8="));
    assert_eq!(info.sample[0][4].as_deref(), Some("123.45"));
}

#[test]
fn non_finite_avro_floats_reach_arrow_without_json_text_loss() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nan.avro");
    write_avro(
        &path,
        r#"{"type":"record","name":"Row","fields":[{"name":"value","type":"double"}]}"#,
        [record([("value", Value::Double(f64::NAN))])],
        Codec::Null,
    );
    let info = iqleb_core::inspect(&path, None).expect("NaN should remain a float value");
    assert_eq!(info.columns[0].ui_type.to_string(), "float");
    assert_eq!(info.sample[0][0].as_deref(), Some("NaN"));
}

#[test]
fn a_uuid_string_keeps_its_text_when_it_is_not_a_uuid_and_a_real_uuid_keeps_rendering() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = Vec::new();
    for text in [
        "550e8400-e29b-41d4-a716-446655440000",
        "not-a-uuid",
        "550E8400E29B41D4A716446655440001",
    ] {
        append_avro_bytes(&mut bytes, text.as_bytes());
    }
    let path = dir.path().join("uuid_text.avro");
    write_raw_ocf(
        &path,
        &record_schema(r#"{"type":"string","logicalType":"uuid"}"#),
        3,
        &bytes,
    );

    assert_eq!(
        schema_of(&inspect(&path)),
        [("a".to_string(), "string".to_string())]
    );
    assert_eq!(
        csv_cells(&path),
        [
            "550e8400-e29b-41d4-a716-446655440000",
            "not-a-uuid",
            "550e8400-e29b-41d4-a716-446655440001"
        ]
    );
}

#[test]
fn a_long_non_uuid_string_in_a_uuid_column_is_charged_like_a_plain_string() {
    let dir = tempfile::tempdir().unwrap();
    let mut payload = Vec::new();
    for _ in 0..3 {
        append_avro_bytes(&mut payload, &vec![b'x'; 20_000_000]);
    }
    let payload = {
        use std::io::Write;
        let mut encoder =
            flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
        encoder.write_all(&payload).unwrap();
        encoder.finish().unwrap()
    };
    let refusal = |name: &str, field_type: &str| {
        let path = dir.path().join(name);
        write_raw_ocf_with_codec(&path, "deflate", &record_schema(field_type), 3, &payload);
        let mut second = std::fs::read(&path).unwrap();
        append_avro_long(&mut second, 3);
        append_avro_long(&mut second, payload.len() as u64);
        second.extend(&payload);
        second.extend([0xa5; 16]);
        std::fs::write(&path, second).unwrap();
        let error = iqleb_core::convert(
            &path,
            &path.with_extension("parquet"),
            &options_for(OutputFormat::Parquet),
            |_| {},
        )
        .unwrap_err();
        (
            error.kind(),
            error.to_string().replace(path.to_str().unwrap(), ""),
        )
    };

    let plain = refusal("plain.avro", r#""string""#);
    assert_eq!(plain.0, "needs-memory", "{plain:?}");
    assert_eq!(
        refusal("uuid.avro", r#"{"type":"string","logicalType":"uuid"}"#),
        plain
    );
}

#[test]
fn a_zero_length_decimal_payload_reads_as_zero_wherever_it_sits() {
    let dir = tempfile::tempdir().unwrap();
    let decimal = r#"{"type":"bytes","logicalType":"decimal","precision":10,"scale":2}"#;
    let cases = [
        ("plain", decimal.to_string(), vec![0u8], "0.00"),
        (
            "union",
            format!(r#"["null",{decimal}]"#),
            vec![2u8, 0u8],
            "0.00",
        ),
        (
            "array",
            format!(r#"{{"type":"array","items":{decimal}}}"#),
            vec![2u8, 0u8, 0u8],
            r#""[""0.00""]""#,
        ),
        (
            "map",
            format!(r#"{{"type":"map","values":{decimal}}}"#),
            vec![2u8, 2u8, b'k', 0u8, 0u8],
            r#""{""k"":""0.00""}""#,
        ),
    ];
    for (name, field_type, payload, expected) in cases {
        let path = dir.path().join(format!("{name}.avro"));
        write_raw_ocf(&path, &record_schema(&field_type), 1, &payload);
        assert_eq!(csv_cells(&path), [expected], "{name}");
        assert!(iqleb_core::inspect(&path, None).is_ok(), "{name}");
    }
}
