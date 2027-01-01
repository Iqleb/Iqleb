use super::avro_support::{
    append_avro_bytes, csv_cells, record, record_schema, write_avro, write_raw_ocf,
    write_spec_fixture, zigzag,
};
use crate::common;
use apache_avro::types::Value;
use apache_avro::Codec;
use arrow::array::{Array, BinaryArray, FixedSizeBinaryArray, ListArray, MapArray, StructArray};
use arrow::datatypes::DataType;
use arrow::ipc::reader::FileReader;
use common::{convert_to, inspect, schema_of};
use iqleb_core::OutputFormat;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};

fn binary_fixture(dir: &Path) -> (PathBuf, Vec<Option<Vec<u8>>>) {
    let path = dir.join("binary.avro");
    let schema = r#"{
      "type":"record","name":"BinaryRow","fields":[
        {"name":"raw","type":"bytes"},
        {"name":"fixed","type":{"type":"fixed","name":"Three","size":3}},
        {"name":"optional","type":["null","bytes"]},
        {"name":"optional_fixed","type":["Three","null"]},
        {"name":"nested","type":{"type":"record","name":"NestedBinary","fields":[
          {"name":"raw","type":["bytes","null"]},
          {"name":"fixed","type":["null","Three"]}
        ]}},
        {"name":"items","type":{"type":"array","items":["null","bytes"]}},
        {"name":"attrs","type":{"type":"map","values":["Three","null"]}}
      ]
    }"#;
    let values = vec![
        Some(vec![0x00, 0xff, 0x61]),
        Some(vec![0x00, 0xfe, 0x61]),
        Some(vec![]),
        Some(b"abc".to_vec()),
        None,
    ];
    let rows = values.iter().map(|bytes| {
        let raw = Value::Bytes(bytes.clone().unwrap_or_default());
        let fixed = Value::Fixed(3, fixed_bytes(bytes));
        let optional = |value: Value, null_first: bool| match bytes {
            Some(_) => Value::Union(u32::from(null_first), Box::new(value)),
            None => Value::Union(u32::from(!null_first), Box::new(Value::Null)),
        };
        record([
            ("raw", raw.clone()),
            ("fixed", fixed.clone()),
            ("optional", optional(raw.clone(), true)),
            ("optional_fixed", optional(fixed.clone(), false)),
            (
                "nested",
                record([
                    ("raw", optional(raw.clone(), false)),
                    ("fixed", optional(fixed.clone(), true)),
                ]),
            ),
            ("items", Value::Array(vec![optional(raw, true)])),
            (
                "attrs",
                Value::Map(HashMap::from([("key".into(), optional(fixed, false))])),
            ),
        ])
    });
    write_avro(&path, schema, rows, Codec::Null);
    (path, values)
}

fn fixed_bytes(value: &Option<Vec<u8>>) -> Vec<u8> {
    value
        .as_ref()
        .filter(|bytes| !bytes.is_empty())
        .cloned()
        .unwrap_or_else(|| vec![0; 3])
}

fn assert_binary_values(array: &dyn Array, expected: &[Option<Vec<u8>>], fixed: bool) {
    let actual: Vec<Option<Vec<u8>>> = if fixed {
        assert_eq!(array.data_type(), &DataType::FixedSizeBinary(3));
        array
            .as_any()
            .downcast_ref::<FixedSizeBinaryArray>()
            .unwrap()
            .iter()
            .map(|value| value.map(<[u8]>::to_vec))
            .collect()
    } else {
        assert_eq!(array.data_type(), &DataType::Binary);
        array
            .as_any()
            .downcast_ref::<BinaryArray>()
            .unwrap()
            .iter()
            .map(|value| value.map(<[u8]>::to_vec))
            .collect()
    };
    assert_eq!(actual, expected);
}

#[test]
fn binary_values_preserve_exact_bytes_in_records_unions_and_collections() {
    let dir = tempfile::tempdir().unwrap();
    let (path, values) = binary_fixture(dir.path());
    for output in [OutputFormat::Parquet, OutputFormat::Arrow] {
        let converted = convert_to(&path, output);
        let file = File::open(converted).unwrap();
        let batches = match output {
            OutputFormat::Parquet => ParquetRecordBatchReaderBuilder::try_new(file)
                .unwrap()
                .build()
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap(),
            OutputFormat::Arrow => FileReader::try_new(file, None)
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap(),
            _ => unreachable!(),
        };
        assert_eq!(batches.len(), 1);
        let batch = &batches[0];
        let required: Vec<_> = values
            .iter()
            .map(|v| Some(v.clone().unwrap_or_default()))
            .collect();
        let fixed: Vec<_> = values.iter().map(|v| Some(fixed_bytes(v))).collect();
        let optional_fixed: Vec<_> = values
            .iter()
            .map(|v| v.as_ref().map(|_| fixed_bytes(v)))
            .collect();
        assert_binary_values(batch.column(0).as_ref(), &required, false);
        assert_binary_values(batch.column(1).as_ref(), &fixed, true);
        assert_binary_values(batch.column(2).as_ref(), &values, false);
        assert_binary_values(batch.column(3).as_ref(), &optional_fixed, true);
        let nested = batch
            .column(4)
            .as_any()
            .downcast_ref::<StructArray>()
            .unwrap();
        assert_binary_values(nested.column(0).as_ref(), &values, false);
        assert_binary_values(nested.column(1).as_ref(), &optional_fixed, true);
        let items = batch
            .column(5)
            .as_any()
            .downcast_ref::<ListArray>()
            .unwrap();
        assert_binary_values(items.values().as_ref(), &values, false);
        let attrs = batch.column(6).as_any().downcast_ref::<MapArray>().unwrap();
        assert_binary_values(attrs.values().as_ref(), &optional_fixed, true);
    }
}

#[test]
fn binary_values_use_canonical_base64_in_json_and_csv() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = binary_fixture(dir.path());
    let json = convert_to(&path, OutputFormat::Json);
    let actual: serde_json::Value = serde_json::from_slice(&std::fs::read(json).unwrap()).unwrap();
    let values = [
        Some("base64:AP9h"),
        Some("base64:AP5h"),
        Some("base64:"),
        Some("base64:YWJj"),
        None,
    ];
    let expected: Vec<_> = values
        .iter()
        .enumerate()
        .map(|(i, value)| {
            let fixed = if i == 2 || i == 4 {
                "base64:AAAA"
            } else {
                value.unwrap()
            };
            let optional_fixed = value.map(|_| fixed);
            serde_json::json!({
                "raw": value.unwrap_or("base64:"), "fixed": fixed,
                "optional": value, "optional_fixed": optional_fixed,
                "nested": {"raw": value, "fixed": optional_fixed},
                "items": [value], "attrs": {"key": optional_fixed}
            })
        })
        .collect();
    assert_eq!(actual, serde_json::json!(expected));
    let csv = convert_to(&path, OutputFormat::Csv);
    let info = inspect(&csv);
    assert_eq!(info.sample.len(), expected.len());
    for (row, expected) in info.sample.iter().zip(&expected) {
        for (column, actual) in info.columns.iter().zip(row) {
            match &expected[&column.name] {
                serde_json::Value::String(value) => {
                    assert_eq!(actual.as_deref(), Some(value.as_str()))
                }
                serde_json::Value::Null => assert_eq!(actual, &None),
                value => assert_eq!(
                    serde_json::from_str::<serde_json::Value>(actual.as_deref().unwrap()).unwrap(),
                    *value
                ),
            }
        }
    }
}

#[test]
fn bytes_and_fixed_columns_inspect_as_binary() {
    let dir = tempfile::tempdir().unwrap();
    let (path, _) = binary_fixture(dir.path());
    assert_eq!(
        schema_of(&inspect(&path)),
        vec![
            ("raw".into(), "binary".into()),
            ("fixed".into(), "binary".into()),
            ("optional".into(), "binary".into()),
            ("optional_fixed".into(), "binary".into()),
            ("nested".into(), "nested".into()),
            ("items".into(), "nested".into()),
            ("attrs".into(), "nested".into()),
        ]
    );
}

#[test]
fn binary_union_text_preserves_payloads_and_distinguishes_reserved_strings() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("binary-union.avro");
    let schema = r#"{
      "type":"record","name":"UnionRow","fields":[{"name":"choice","type":[
        "null","bytes",{"type":"fixed","name":"Three","size":3},"string",
        {"type":"record","name":"NestedChoice","fields":[
          {"name":"raw","type":["null","bytes"]},
          {"name":"fixed","type":"Three"},
          {"name":"items","type":{"type":"array","items":"bytes"}},
          {"name":"attrs","type":{"type":"map","values":"bytes"}},
          {"name":"amount","type":{"type":"bytes","logicalType":"decimal","precision":9,"scale":2}}
        ]}
      ]}]
    }"#;
    let variants = [
        (0, Value::Null),
        (1, Value::Bytes(vec![0x00, 0xff, 0x61])),
        (1, Value::Bytes(vec![0x00, 0xfe, 0x61])),
        (1, Value::Bytes(vec![])),
        (2, Value::Fixed(3, vec![0x00, 0xff, 0x61])),
        (3, Value::String("base64:AP9h".into())),
        (3, Value::String("text:base64:AP9h".into())),
        (3, Value::String("hello".into())),
        (
            4,
            record([
                (
                    "raw",
                    Value::Union(1, Box::new(Value::Bytes(vec![0x00, 0xfe, 0x61]))),
                ),
                ("fixed", Value::Fixed(3, vec![0x00, 0xff, 0x61])),
                (
                    "items",
                    Value::Array(vec![Value::Bytes(vec![]), Value::Bytes(vec![0xff])]),
                ),
                (
                    "attrs",
                    Value::Map(HashMap::from([(
                        "key".into(),
                        Value::Bytes(vec![0xff, 0xfe]),
                    )])),
                ),
                (
                    "amount",
                    Value::Decimal(apache_avro::Decimal::from(vec![0x30, 0x39])),
                ),
            ]),
        ),
    ];
    write_avro(
        &path,
        schema,
        variants
            .into_iter()
            .map(|(index, value)| record([("choice", Value::Union(index, Box::new(value)))])),
        Codec::Null,
    );
    let nested = serde_json::json!({
        "raw":"base64:AP5h","fixed":"base64:AP9h",
        "items":["base64:","base64:/w=="],"attrs":{"key":"base64://4="},"amount":"123.45"
    })
    .to_string();
    let expected: Vec<_> = [
        None,
        Some("base64:AP9h"),
        Some("base64:AP5h"),
        Some("base64:"),
        Some("base64:AP9h"),
        Some("text:base64:AP9h"),
        Some("text:text:base64:AP9h"),
        Some("hello"),
        Some(nested.as_str()),
    ]
    .into_iter()
    .map(|value| vec![value.map(str::to_string)])
    .collect();
    for output in [
        OutputFormat::Json,
        OutputFormat::Csv,
        OutputFormat::Parquet,
        OutputFormat::Arrow,
    ] {
        let converted = convert_to(&path, output);
        assert_eq!(inspect(&converted).sample, expected, "{output:?}");
    }
}

#[test]
fn fixed_spec_fixture_reads_without_the_dependency_writer() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("manual.avro");
    write_spec_fixture(&path);

    let info = inspect(&path);
    assert_eq!(
        schema_of(&info),
        vec![
            ("id".into(), "integer".into()),
            ("name".into(), "string".into()),
        ]
    );
    assert_eq!(info.sample[0][0].as_deref(), Some("7"));
    assert_eq!(info.sample[0][1].as_deref(), Some("manual"));
}

#[test]
fn a_bytes_field_marked_uuid_is_plain_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = Vec::new();
    append_avro_bytes(&mut bytes, b"abc");
    bytes.extend(zigzag(1));
    append_avro_bytes(&mut bytes, &[0; 16]);
    bytes.extend(zigzag(2));
    let path = dir.path().join("uuid_bytes.avro");
    write_raw_ocf(
        &path,
        r#"{"type":"record","name":"R","fields":[{"name":"id","type":{"type":"bytes","logicalType":"uuid"}},{"name":"n","type":"int"}]}"#,
        2,
        &bytes,
    );

    assert_eq!(
        schema_of(&inspect(&path)),
        [
            ("id".to_string(), "binary".to_string()),
            ("n".to_string(), "integer".to_string())
        ]
    );
    assert_eq!(
        csv_cells(&path),
        ["base64:YWJj,1", "base64:AAAAAAAAAAAAAAAAAAAAAA==,2"]
    );
    let parquet = convert_to(&path, OutputFormat::Parquet);
    let batch = ParquetRecordBatchReaderBuilder::try_new(File::open(parquet).unwrap())
        .unwrap()
        .build()
        .unwrap()
        .next()
        .unwrap()
        .unwrap();
    assert_eq!(batch.column(0).data_type(), &DataType::Binary);
}

#[test]
fn a_uuid_bytes_union_branch_array_item_and_map_value_are_plain_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = zigzag(1);
    append_avro_bytes(&mut bytes, b"ab");
    bytes.extend(zigzag(1));
    append_avro_bytes(&mut bytes, b"c");
    bytes.push(0);
    bytes.extend(zigzag(1));
    append_avro_bytes(&mut bytes, b"k");
    append_avro_bytes(&mut bytes, b"d");
    bytes.push(0);
    let path = dir.path().join("uuid_nested.avro");
    write_raw_ocf(
        &path,
        r#"{"type":"record","name":"R","fields":[
            {"name":"u","type":["null",{"type":"bytes","logicalType":"uuid"}]},
            {"name":"a","type":{"type":"array","items":{"type":"bytes","logicalType":"uuid"}}},
            {"name":"m","type":{"type":"map","values":{"type":"bytes","logicalType":"uuid"}}}]}"#,
        1,
        &bytes,
    );

    assert_eq!(
        schema_of(&inspect(&path)),
        [
            ("u".to_string(), "binary".to_string()),
            ("a".to_string(), "nested".to_string()),
            ("m".to_string(), "nested".to_string())
        ]
    );
    let jsonl = std::fs::read_to_string(convert_to(&path, OutputFormat::Jsonl)).unwrap();
    let row: serde_json::Value = serde_json::from_str(jsonl.lines().next().unwrap()).unwrap();
    assert_eq!(row["u"], "base64:YWI=");
    assert_eq!(row["a"], serde_json::json!(["base64:Yw=="]));
    assert_eq!(row["m"], serde_json::json!({"k": "base64:ZA=="}));
}

#[test]
fn a_fixed_uuid_converts_and_a_fixed_uuid_of_another_size_stays_fixed() {
    let dir = tempfile::tempdir().unwrap();
    let sixteen = dir.path().join("uuid_fixed16.avro");
    write_raw_ocf(
        &sixteen,
        &record_schema(r#"{"type":"fixed","name":"F","size":16,"logicalType":"uuid"}"#),
        1,
        &[1; 16],
    );
    assert_eq!(
        csv_cells(&sixteen),
        ["01010101-0101-0101-0101-010101010101"]
    );

    let fifteen = dir.path().join("uuid_fixed15.avro");
    write_raw_ocf(
        &fifteen,
        &record_schema(r#"{"type":"fixed","name":"F","size":15,"logicalType":"uuid"}"#),
        1,
        &[1; 15],
    );
    assert_eq!(csv_cells(&fifteen), ["base64:AQEBAQEBAQEBAQEBAQEB"]);
}
