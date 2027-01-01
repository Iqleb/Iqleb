use super::support::*;
use crate::common;
use crate::common::parquet_footer::parquet_bytes;
use arrow::array::{
    ArrayRef, Float64Array, Int64Array, ListBuilder, MapBuilder, RecordBatch, StringBuilder,
    StructArray,
};
use arrow::datatypes::{DataType, Field};
use common::{convert_to, schema_of};
use iqleb_core::{inspect, IqlebError, OutputFormat};
use parquet::arrow::ArrowWriter;
use std::fs::File;
use std::path::Path;
use std::sync::Arc;

fn write_nested_parquet(path: &Path) {
    let lat = Arc::new(Float64Array::from(vec![1.5, 3.5])) as ArrayRef;
    let lon = Arc::new(Float64Array::from(vec![2.5, 4.5])) as ArrayRef;
    let point = StructArray::from(vec![
        (Arc::new(Field::new("lat", DataType::Float64, true)), lat),
        (Arc::new(Field::new("lon", DataType::Float64, true)), lon),
    ]);

    let mut tags = ListBuilder::new(StringBuilder::new());
    tags.values().append_value("x");
    tags.values().append_value("y");
    tags.append(true);
    tags.append(false);
    let tags = tags.finish();

    let mut attrs = MapBuilder::new(None, StringBuilder::new(), Int64Array::builder(0));
    attrs.keys().append_value("a");
    attrs.values().append_value(1);
    attrs.append(true).unwrap();
    attrs.keys().append_value("b");
    attrs.values().append_value(2);
    attrs.keys().append_value("c");
    attrs.values().append_value(3);
    attrs.append(true).unwrap();
    let attrs = attrs.finish();

    let id = Arc::new(Int64Array::from(vec![1, 2])) as ArrayRef;
    write_parquet(
        path,
        vec![
            ("id", id),
            ("point", Arc::new(point)),
            ("tags", Arc::new(tags)),
            ("attrs", Arc::new(attrs)),
        ],
    );
}

#[test]
fn nested_parquet_columns_keep_their_nesting() {
    let dir = tempfile::tempdir().unwrap();
    let parquet = dir.path().join("nested.parquet");
    write_nested_parquet(&parquet);

    let info = inspect(&parquet, None).unwrap();
    assert_eq!(
        schema_of(&info),
        vec![
            ("id".to_string(), "integer".to_string()),
            ("point".to_string(), "nested".to_string()),
            ("tags".to_string(), "nested".to_string()),
            ("attrs".to_string(), "nested".to_string()),
        ]
    );
    assert_eq!(info.row_count, Some(2));

    assert_eq!(
        info.sample[0][1],
        Some(r#"{"lat":1.5,"lon":2.5}"#.to_string())
    );
    assert_eq!(info.sample[0][2], Some(r#"["x","y"]"#.to_string()));
    assert_eq!(info.sample[0][3], Some(r#"{"a":1}"#.to_string()));
    assert_eq!(
        info.sample[1][1],
        Some(r#"{"lat":3.5,"lon":4.5}"#.to_string())
    );
    assert_eq!(info.sample[1][2], None);
    assert_eq!(info.sample[1][3], Some(r#"{"b":2,"c":3}"#.to_string()));
}

#[test]
fn nested_parquet_converts_to_jsonl() {
    let dir = tempfile::tempdir().unwrap();
    let parquet = dir.path().join("nested.parquet");
    write_nested_parquet(&parquet);

    let jsonl = convert_to(&parquet, OutputFormat::Jsonl);
    let text = std::fs::read_to_string(&jsonl).unwrap();
    let first: serde_json::Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
    assert_eq!(first["id"], serde_json::json!(1));
    assert_eq!(first["point"], serde_json::json!({"lat": 1.5, "lon": 2.5}));
    assert_eq!(first["tags"], serde_json::json!(["x", "y"]));
    assert_eq!(first["attrs"], serde_json::json!({"a": 1}));

    let second: serde_json::Value = serde_json::from_str(text.lines().nth(1).unwrap()).unwrap();
    assert_eq!(second["tags"], serde_json::Value::Null);
}

#[test]
fn narrow_integer_leaves_normalize_instead_of_vanishing() {
    use arrow::array::Int32Array;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i32.parquet");
    let inner = Arc::new(Int32Array::from(vec![7, 8])) as ArrayRef;
    let s = StructArray::from(vec![(
        Arc::new(Field::new("n", DataType::Int32, true)),
        inner,
    )]);
    let batch = RecordBatch::try_from_iter(vec![("s", Arc::new(s) as ArrayRef)]).unwrap();
    std::fs::write(&path, parquet_bytes(&batch, None)).unwrap();

    let info = inspect(&path, None).unwrap();
    assert_eq!(info.columns[0].ui_type.to_string(), "nested");
    assert_eq!(info.sample[0][0], Some(r#"{"n":7}"#.to_string()));
    assert_eq!(info.sample[1][0], Some(r#"{"n":8}"#.to_string()));
}

#[test]
fn unsupported_parquet_column_error_still_renders() {
    let err = IqlebError::UnsupportedParquetColumn {
        column: "u".to_string(),
        datatype: "Union".to_string(),
    };
    assert_eq!(err.kind(), "unsupported-parquet-column");
    assert!(err.to_string().contains("nested data"));
}

#[test]
fn parquet_to_arrow_keeps_required_fields_and_metadata_across_row_groups() {
    let dir = tempfile::tempdir().unwrap();
    let parquet = dir.path().join("required.parquet");
    let batches = crate::arrow_ipc::required_batches();
    let props = parquet::file::properties::WriterProperties::builder()
        .set_max_row_group_row_count(Some(2))
        .build();
    let mut writer = ArrowWriter::try_new(
        File::create(&parquet).unwrap(),
        batches[0].schema(),
        Some(props),
    )
    .unwrap();
    batches
        .iter()
        .for_each(|batch| writer.write(batch).unwrap());
    writer.close().unwrap();

    let arrow = converted(&parquet, OutputFormat::Arrow);

    let reader =
        arrow::ipc::reader::FileReader::try_new(File::open(&arrow).unwrap(), None).unwrap();
    crate::arrow_ipc::assert_schema_preserved(reader.schema().as_ref());
    let rows: usize = reader.map(|batch| batch.unwrap().num_rows()).sum();
    assert_eq!(rows, 6);
}
