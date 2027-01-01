use crate::common;
use crate::common::error_fields::tag_text;
use crate::common::options::options_for;
use apache_avro::types::Value;
use apache_avro::{Codec, Schema, Writer};
use arrow::array::{ArrayRef, Float64Array, Int64Array, RecordBatch, StringArray};
use iqleb_core::{IqlebError, OutputFormat};
use parquet::basic::Compression;
use parquet::file::properties::WriterProperties;
use std::path::Path;
use std::sync::Arc;

pub(super) const BANNED: [&str; 12] = [
    "Parquet argument error",
    "External:",
    "{levels",
    "StructArrayReader",
    "Cannot convert",
    "Failed to decompress",
    "Invalid sync marker",
    "failed to fill whole buffer",
    "Bad Snappy",
    "snappy",
    "flate",
    "isn't valid UTF-8",
];

pub(super) fn avro_scored_bytes(codec: Codec) -> Vec<u8> {
    let schema = Schema::parse_str(
        r#"{"type":"record","name":"r","fields":[{"name":"id","type":"long"},{"name":"name","type":"string"},{"name":"score","type":"double"}]}"#,
    )
    .unwrap();
    let mut writer = Writer::with_codec(&schema, Vec::new(), codec).unwrap();
    for i in 0..40i64 {
        writer
            .append_value(Value::Record(vec![
                ("id".to_string(), Value::Long(i)),
                ("name".to_string(), Value::String(format!("name{i}"))),
                ("score".to_string(), Value::Double(i as f64 * 1.5)),
            ]))
            .unwrap();
    }
    writer.into_inner().unwrap()
}

pub(super) fn avro_nested_bytes() -> Vec<u8> {
    let schema = Schema::parse_str(
        r#"{"type":"record","name":"n","fields":[
            {"name":"id","type":"long"},
            {"name":"arr","type":{"type":"array","items":"int"}},
            {"name":"m","type":{"type":"map","values":"string"}},
            {"name":"rec","type":{"type":"record","name":"inner","fields":[{"name":"a","type":"float"},{"name":"b","type":"boolean"}]}},
            {"name":"u","type":["null","string"]},
            {"name":"e","type":{"type":"enum","name":"col","symbols":["RED","GREEN"]}},
            {"name":"fx","type":{"type":"fixed","name":"f4","size":4}}
        ]}"#,
    )
    .unwrap();
    let mut writer = Writer::new(&schema, Vec::new()).unwrap();
    for i in 0..40i32 {
        writer
            .append_value(Value::Record(vec![
                ("id".to_string(), Value::Long(i64::from(i))),
                ("arr".to_string(), Value::Array(vec![Value::Int(i)])),
                (
                    "m".to_string(),
                    Value::Map([("k".to_string(), Value::String(format!("v{i}")))].into()),
                ),
                (
                    "rec".to_string(),
                    Value::Record(vec![
                        ("a".to_string(), Value::Float(i as f32 * 0.5)),
                        ("b".to_string(), Value::Boolean(i % 2 == 0)),
                    ]),
                ),
                (
                    "u".to_string(),
                    Value::Union(1, Box::new(Value::String(format!("s{i}")))),
                ),
                ("e".to_string(), Value::Enum(0, "RED".to_string())),
                ("fx".to_string(), Value::Fixed(4, b"abcd".to_vec())),
            ]))
            .unwrap();
    }
    writer.into_inner().unwrap()
}

pub(super) fn avro_data_blocks(bytes: &[u8]) -> std::ops::Range<usize> {
    let sync = &bytes[bytes.len() - 16..];
    let header_end = bytes.windows(16).position(|window| window == sync).unwrap() + 16;
    header_end..bytes.len()
}

pub(crate) fn convert_error(path: &Path) -> Option<IqlebError> {
    let options = options_for(OutputFormat::Csv);
    iqleb_core::convert(path, &path.with_extension("csv"), &options, |_| {}).err()
}

pub(super) fn refused_ending(dir: &Path, name: &str, bytes: Vec<u8>, ending: &str) -> IqlebError {
    let error = convert_error(&common::write_file(dir, name, bytes)).unwrap();
    assert!(error.to_string().ends_with(ending), "{error}");
    error
}

pub(crate) fn mutants(
    dir: &Path,
    name: &str,
    bytes: &[u8],
    offsets: std::ops::Range<usize>,
    xor: u8,
) -> Vec<(std::path::PathBuf, IqlebError)> {
    offsets
        .filter_map(|offset| {
            let mut damaged = bytes.to_vec();
            damaged[offset] ^= xor;
            let path = common::write_file(dir, &format!("{offset}-{name}"), damaged);
            convert_error(&path).map(|error| (path, error))
        })
        .collect()
}

pub(super) fn assert_damage_wording(
    mutants: &[(std::path::PathBuf, IqlebError)],
    expected: &str,
    tag: &str,
) {
    for (_, error) in mutants {
        let message = error.to_string();
        for banned in BANNED {
            assert!(!message.contains(banned), "{banned}: {message}");
        }
    }
    let damaged = mutants
        .iter()
        .filter(|(_, error)| error.to_string().ends_with(expected))
        .collect::<Vec<_>>();
    assert!(!damaged.is_empty(), "no mutant reached the data stage");
    for (path, error) in damaged {
        assert_eq!(error.kind(), "invalid-data", "{error}");
        assert!(error.to_string().contains(" isn't valid — "), "{error}");
        assert_eq!(tag_text(error), tag, "{error}");
        let inspected = iqleb_core::inspect(path, None).unwrap_err();
        assert_eq!(inspected.to_string(), error.to_string());
    }
}

pub(super) const AVRO_FAMILY: &str = "expected an Avro object container file: ";

pub(super) const AVRO_LIBRARY_TEXT: [&str; 11] = [
    "Failed to get JSON",
    "No `",
    "Cannot convert",
    "Unknown primitive type",
    "Invalid schema name",
    "Invalid field name",
    "Map key is not a string",
    "Failed to read",
    "failed to fill whole buffer",
    "Invalid utf-8",
    "Fixed schema has no",
];

pub(super) fn assert_avro_plain(error: &IqlebError, path: &Path) {
    let message = error.to_string();
    for banned in AVRO_LIBRARY_TEXT {
        assert!(!message.contains(banned), "{banned}: {message}");
    }
    let inspected = iqleb_core::inspect(path, None).unwrap_err();
    assert_eq!(inspected.to_string(), message);
}

pub(super) fn avro_sweep(dir: &Path, bytes: &[u8], offsets: std::ops::Range<usize>) -> Vec<String> {
    let mut wordings = Vec::new();
    for xor in [0x40, 0x01] {
        for (path, error) in mutants(dir, "bad.avro", bytes, offsets.clone(), xor) {
            let message = error.to_string();
            for banned in ["Failed to read", "failed to fill whole buffer"] {
                assert!(!message.contains(banned), "{banned}: {message}");
            }
            let refused_elsewhere = error.kind() != "invalid-data"
                || message.ends_with("wrong magic in header")
                || message.contains("Unable to allocate");
            if refused_elsewhere {
                continue;
            }
            assert_avro_plain(&error, &path);
            wordings.push(message.split_once(AVRO_FAMILY).unwrap().1.to_string());
        }
    }
    wordings
}

pub(super) fn varint(value: i64) -> Vec<u8> {
    let mut rest = ((value << 1) ^ (value >> 63)) as u64;
    let mut out = Vec::new();
    while rest >= 0x80 {
        out.push((rest & 0x7f) as u8 | 0x80);
        rest >>= 7;
    }
    out.push(rest as u8);
    out
}

pub(crate) fn parquet_bytes(compression: Compression) -> Vec<u8> {
    let columns: Vec<(&str, ArrayRef)> = vec![
        ("id", Arc::new(Int64Array::from_iter_values(0..40))),
        (
            "name",
            Arc::new(StringArray::from_iter_values(
                (0..40).map(|i| format!("name{i}")),
            )),
        ),
        (
            "score",
            Arc::new(Float64Array::from_iter_values(
                (0..40).map(|i| i as f64 * 1.5),
            )),
        ),
    ];
    let batch = RecordBatch::try_from_iter(columns).unwrap();
    let properties = WriterProperties::builder()
        .set_compression(compression)
        .build();
    common::parquet_footer::parquet_bytes(&batch, Some(properties))
}
