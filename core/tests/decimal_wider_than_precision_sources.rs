use apache_avro::types::Value;
use apache_avro::{Codec, Schema, Writer};
use arrow::array::{Decimal128Array, RecordBatch};
use arrow::datatypes::{DataType, Field, Schema as ArrowSchema};
use iqleb_core::OutputFormat;
use std::fs;
use std::sync::Arc;

use crate::common::arrow_fixtures::write_parquet;
use crate::common::convert_to;

#[test]
fn a_parquet_decimal_wider_than_its_precision_keeps_every_digit() {
    let dir = tempfile::tempdir().unwrap();
    let kind = DataType::Decimal128(3, 2);
    let schema = Arc::new(ArrowSchema::new(vec![Field::new("d", kind.clone(), true)]));
    let column = Decimal128Array::from(vec![12810, 999, -12810, 5]).with_data_type(kind);
    let batch = RecordBatch::try_new(schema, vec![Arc::new(column)]).unwrap();
    let path = dir.path().join("wide.parquet");
    write_parquet(&path, &batch);
    let csv = fs::read_to_string(convert_to(&path, OutputFormat::Csv)).unwrap();
    assert_eq!(csv, "d\n128.10\n9.99\n-128.10\n0.05\n");
}

#[test]
fn an_avro_decimal_wider_than_its_precision_keeps_every_digit() {
    let dir = tempfile::tempdir().unwrap();
    let schema = Schema::parse_str(
        r#"{"type":"record","name":"r","fields":[{"name":"d","type":{"type":"bytes","logicalType":"decimal","precision":3,"scale":2}}]}"#,
    )
    .unwrap();
    let mut writer = Writer::with_codec(&schema, Vec::new(), Codec::Null).unwrap();
    for bytes in [vec![0x30, 0x39], vec![0xcf, 0xc7]] {
        let value = Value::Record(vec![(
            "d".into(),
            Value::Decimal(apache_avro::Decimal::from(bytes)),
        )]);
        writer.append_value_ref(&value).unwrap();
    }
    let path = dir.path().join("wide.avro");
    fs::write(&path, writer.into_inner().unwrap()).unwrap();
    let csv = fs::read_to_string(convert_to(&path, OutputFormat::Csv)).unwrap();
    assert_eq!(csv, "d\n123.45\n-123.45\n");
}
