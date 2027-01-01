use crate::common;
use apache_avro::types::Value;
use apache_avro::{Codec, Schema, Writer};
use common::convert_to;
use iqleb_core::OutputFormat;
use std::fs::File;
use std::path::Path;

pub(super) fn write_avro(
    path: &Path,
    schema: &str,
    rows: impl IntoIterator<Item = Value>,
    codec: Codec,
) {
    let schema = Schema::parse_str(schema).expect("valid test schema");
    let file = File::create(path).expect("create Avro fixture");
    let mut writer = Writer::with_codec(&schema, file, codec).expect("create Avro writer");
    for row in rows {
        writer.append_value(row).expect("append Avro row");
    }
    writer.flush().expect("finish Avro fixture");
}

pub(super) fn record(fields: impl IntoIterator<Item = (&'static str, Value)>) -> Value {
    Value::Record(
        fields
            .into_iter()
            .map(|(name, value)| (name.to_string(), value))
            .collect(),
    )
}

pub(super) fn write_spec_fixture(path: &Path) {
    write_raw_ocf(
        path,
        r#"{"type":"record","name":"Manual","fields":[{"name":"id","type":"long"},{"name":"name","type":"string"}]}"#,
        1,
        b"\x0e\x0cmanual",
    );
}

pub(super) fn append_avro_long(bytes: &mut Vec<u8>, value: u64) {
    let mut encoded = value << 1;
    loop {
        let mut byte = (encoded & 0x7f) as u8;
        encoded >>= 7;
        if encoded != 0 {
            byte |= 0x80;
        }
        bytes.push(byte);
        if encoded == 0 {
            break;
        }
    }
}

pub(super) fn append_avro_bytes(bytes: &mut Vec<u8>, value: &[u8]) {
    append_avro_long(bytes, value.len() as u64);
    bytes.extend(value);
}

pub(super) fn write_raw_ocf(path: &Path, schema: &str, object_count: u64, payload: &[u8]) {
    write_raw_ocf_with_codec(path, "null", schema, object_count, payload);
}

pub(super) fn write_raw_ocf_with_codec(
    path: &Path,
    codec: &str,
    schema: &str,
    object_count: u64,
    payload: &[u8],
) {
    let sync = [0xa5; 16];
    let mut bytes = b"Obj\x01".to_vec();
    append_avro_long(&mut bytes, 2);
    append_avro_bytes(&mut bytes, b"avro.schema");
    append_avro_bytes(&mut bytes, schema.as_bytes());
    append_avro_bytes(&mut bytes, b"avro.codec");
    append_avro_bytes(&mut bytes, codec.as_bytes());
    append_avro_long(&mut bytes, 0);
    bytes.extend(sync);
    if object_count != 0 {
        append_avro_long(&mut bytes, object_count);
        append_avro_long(&mut bytes, payload.len() as u64);
        bytes.extend(payload);
        bytes.extend(sync);
    }
    std::fs::write(path, bytes).expect("write fixed Avro fixture");
}

pub(super) const SCALAR_SCHEMA: &str = r#"
{
  "type": "record",
  "name": "ScalarRow",
  "fields": [
    {"name": "id", "type": "long"},
    {"name": "score", "type": ["null", "double"], "default": null},
    {"name": "name", "type": "string"},
    {"name": "active", "type": "boolean"},
    {"name": "joined", "type": {"type": "int", "logicalType": "date"}},
    {"name": "seen", "type": {"type": "long", "logicalType": "timestamp-micros"}}
  ]
}
"#;

pub(super) fn zigzag(value: i64) -> Vec<u8> {
    let mut remaining = ((value << 1) ^ (value >> 63)) as u64;
    let mut out = Vec::new();
    while remaining >= 0x80 {
        out.push((remaining & 0x7f) as u8 | 0x80);
        remaining >>= 7;
    }
    out.push(remaining as u8);
    out
}

pub(super) const TEXT_ROW_SCHEMA: &str = r#"{"type":"record","name":"R","fields":[{"name":"i","type":"long"},{"name":"s","type":"string"}]}"#;

pub(super) fn record_schema(field_type: &str) -> String {
    format!(r#"{{"type":"record","name":"R","fields":[{{"name":"a","type":{field_type}}}]}}"#)
}

pub(super) fn csv_cells(path: &Path) -> Vec<String> {
    std::fs::read_to_string(convert_to(path, OutputFormat::Csv))
        .unwrap()
        .lines()
        .skip(1)
        .map(str::to_string)
        .collect()
}

pub(super) fn named_record(index: u32) -> String {
    format!("R{index}")
}

pub(super) fn definition(fan: u32, depth: u32) -> String {
    if depth == 0 {
        return r#"{"type":"record","name":"R0","fields":[{"name":"x","type":"long"}]}"#
            .to_string();
    }
    let mut fields = vec![format!(
        r#"{{"name":"f0","type":{}}}"#,
        definition(fan, depth - 1)
    )];
    for index in 1..fan {
        fields.push(format!(
            r#"{{"name":"f{index}","type":"{}"}}"#,
            named_record(depth - 1)
        ));
    }
    format!(
        r#"{{"type":"record","name":"{}","fields":[{}]}}"#,
        named_record(depth),
        fields.join(",")
    )
}

pub(super) fn schema_with_nested_reuse(fan: u32, depth: u32) -> String {
    format!(
        r#"{{"type":"record","name":"Row","fields":[{{"name":"v","type":{}}}]}}"#,
        definition(fan, depth)
    )
}

pub(super) fn schema_reusing_a_record(width: usize, uses: usize, extra_refs: usize) -> String {
    schema_reusing_a_record_through("record", width, uses, extra_refs)
}

pub(super) fn schema_reusing_a_record_through(
    container: &str,
    width: usize,
    uses: usize,
    extra_refs: usize,
) -> String {
    let wide = (0..width)
        .map(|index| format!(r#"{{"name":"c{index}","type":"F"}}"#))
        .collect::<Vec<_>>()
        .join(",");
    let wrapped = match container {
        "array" => r#"{"type":"array","items":"W"}"#,
        "map" => r#"{"type":"map","values":"W"}"#,
        "union" => r#"["null","W"]"#,
        _ => r#""W""#,
    };
    let mut fields = vec![
        r#"{"name":"f","type":{"type":"fixed","name":"F","size":1}}"#.to_string(),
        format!(r#"{{"name":"w0","type":{{"type":"record","name":"W","fields":[{wide}]}}}}"#),
    ];
    fields.extend((1..=uses).map(|index| format!(r#"{{"name":"w{index}","type":{wrapped}}}"#)));
    fields.extend((0..extra_refs).map(|index| format!(r#"{{"name":"g{index}","type":"F"}}"#)));
    format!(
        r#"{{"type":"record","name":"Row","fields":[{}]}}"#,
        fields.join(",")
    )
}

pub(super) fn schema_with_chained_reuse(fan: usize, depth: usize) -> String {
    let mut fields = vec![
        r#"{"name":"a0","type":{"type":"record","name":"T0","fields":[{"name":"x","type":"long"}]}}"#
            .to_string(),
    ];
    for level in 1..=depth {
        let members = (0..fan)
            .map(|index| format!(r#"{{"name":"m{index}","type":"T{}"}}"#, level - 1))
            .collect::<Vec<_>>()
            .join(",");
        fields.push(format!(
            r#"{{"name":"a{level}","type":{{"type":"record","name":"T{level}","fields":[{members}]}}}}"#
        ));
    }
    format!(
        r#"{{"type":"record","name":"Row","fields":[{}]}}"#,
        fields.join(",")
    )
}
