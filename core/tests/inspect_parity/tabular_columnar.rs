use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use arrow::array::{
    ArrayRef, BooleanArray, Date32Array, Float64Array, Int32Array, Int64Array, ListArray,
    RecordBatch, StringArray,
};
use arrow::datatypes::{Int32Type, Schema};
use iqleb_core::{
    convert, ConvertOptions, CsvOptions, InputFormat, Inspection, OutputFormat, SheetSelector,
};
use tempfile::TempDir;

use crate::support::{assert_table_parity, inspected, names};

fn converted_schema(input: &Path, to: OutputFormat, sheet: Option<&str>) -> (Schema, u64) {
    let dir = tempfile::tempdir().expect("temp dir");
    let output = dir.path().join(format!("out.{}", to.extension()));
    let options = ConvertOptions {
        to,
        sheet: sheet.map(|name| SheetSelector::Name(name.to_owned())),
        ..Default::default()
    };
    let report = convert(input, &output, &options, |_| {}).expect("convert");
    let file = File::open(&output).expect("open output");
    let (schema, rows) = if to == OutputFormat::Parquet {
        let builder = parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder::try_new(file)
            .expect("Parquet output");
        let schema = builder.schema().as_ref().clone();
        let rows = builder
            .build()
            .expect("reader")
            .map(|batch| batch.expect("batch").num_rows() as u64)
            .sum();
        (schema, rows)
    } else {
        let reader = arrow::ipc::reader::FileReader::try_new(file, None).expect("Arrow output");
        let schema = reader.schema().as_ref().clone();
        let rows = reader
            .map(|batch| batch.expect("batch").num_rows() as u64)
            .sum();
        (schema, rows)
    };
    assert_eq!(report.rows, rows, "report rows");
    (schema, rows)
}

fn assert_schema_parity(input: &Path, sheet: Option<&str>) -> (Inspection, u64) {
    let info = inspected(input, &CsvOptions::default(), sheet);
    let to = if info.format == InputFormat::Parquet {
        OutputFormat::Arrow
    } else {
        OutputFormat::Parquet
    };
    let (schema, rows) = converted_schema(input, to, sheet);
    let written: Vec<(String, String)> = schema
        .fields()
        .iter()
        .map(|field| (field.name().clone(), field.data_type().to_string()))
        .collect();
    let reported: Vec<(String, String)> = info
        .columns
        .iter()
        .map(|column| (column.name.clone(), column.arrow_type.clone()))
        .collect();
    assert_eq!(reported, written, "column names and types");
    if let Some(reported) = info.row_count {
        assert_eq!(reported, rows, "row count");
    }
    (info, rows)
}

fn batch(start: i32, rows: i32) -> RecordBatch {
    let range = start..start + rows;
    let columns: Vec<(&str, ArrayRef)> = vec![
        ("id", Arc::new(Int32Array::from_iter_values(range.clone()))),
        (
            "big",
            Arc::new(Int64Array::from_iter_values(
                range.clone().map(|n| i64::from(n) << 40),
            )),
        ),
        (
            "ratio",
            Arc::new(Float64Array::from_iter(
                range
                    .clone()
                    .map(|n| (n % 3 != 0).then(|| f64::from(n) / 4.0)),
            )),
        ),
        (
            "label",
            Arc::new(StringArray::from_iter_values(
                range.clone().map(|n| format!("r{n}")),
            )),
        ),
        (
            "flag",
            Arc::new(BooleanArray::from_iter(
                range.clone().map(|n| Some(n % 2 == 0)),
            )),
        ),
        (
            "day",
            Arc::new(Date32Array::from_iter_values(range.clone())),
        ),
        (
            "list",
            Arc::new(ListArray::from_iter_primitive::<Int32Type, _, _>(
                range.map(|n| Some(vec![Some(n)])),
            )),
        ),
    ];
    RecordBatch::try_from_iter_with_nullable(
        columns
            .into_iter()
            .map(|(name, column)| (name, column, true)),
    )
    .expect("batch")
}

fn parts() -> [RecordBatch; 3] {
    [batch(0, 40), batch(40, 1), batch(41, 7)]
}

fn target(name: &str) -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join(name);
    (dir, path)
}

fn check_batches(input: &Path, format: InputFormat) {
    let (info, rows) = assert_schema_parity(input, None);
    assert_eq!(info.format, format);
    assert_eq!(info.columns.len(), 7);
    assert_eq!(rows, 48);
    assert_eq!(info.row_count, Some(48));
}

#[test]
fn parquet_row_groups_and_types() {
    let (_dir, input) = target("a.parquet");
    let batches = parts();
    let mut writer = parquet::arrow::ArrowWriter::try_new(
        File::create(&input).expect("create"),
        batches[0].schema(),
        None,
    )
    .expect("writer");
    for part in &batches {
        writer.write(part).expect("write");
        writer.flush().expect("row group");
    }
    writer.close().expect("close");
    check_batches(&input, InputFormat::Parquet);
}

#[test]
fn arrow_ipc_batches_and_types() {
    let (_dir, input) = target("a.arrow");
    let batches = parts();
    let mut writer = arrow::ipc::writer::FileWriter::try_new(
        File::create(&input).expect("create"),
        &batches[0].schema(),
    )
    .expect("writer");
    for part in &batches {
        writer.write(part).expect("write");
    }
    writer.finish().expect("finish");
    check_batches(&input, InputFormat::Arrow);
}

#[test]
fn orc_batches_and_types() {
    let (_dir, input) = target("a.orc");
    let batches = parts();
    let mut writer = orc_rust::ArrowWriterBuilder::new(
        File::create(&input).expect("create"),
        batches[0].project(&[0, 1, 2, 3]).expect("project").schema(),
    )
    .try_build()
    .expect("writer");
    for part in &batches {
        writer
            .write(&part.project(&[0, 1, 2, 3]).expect("project"))
            .expect("write");
    }
    writer.close().expect("close");
    let (info, rows) = assert_schema_parity(&input, None);
    assert_eq!(info.format, InputFormat::Orc);
    assert_eq!(names(&info), ["id", "big", "ratio", "label"]);
    assert_eq!(rows, 48);
    assert_eq!(info.row_count, Some(48));
}

#[test]
fn avro_blocks_and_unions() {
    use apache_avro::types::Value;
    let (_dir, input) = target("a.avro");
    let schema = apache_avro::Schema::parse_str(
        r#"{"type":"record","name":"row","fields":[{"name":"id","type":"long"},{"name":"note","type":["null","string"]},{"name":"tags","type":{"type":"array","items":"int"}}]}"#,
    )
    .expect("schema");
    let mut writer =
        apache_avro::Writer::new(&schema, File::create(&input).expect("create")).expect("writer");
    for n in 0..5i64 {
        let note = if n % 2 == 0 {
            Value::Union(0, Box::new(Value::Null))
        } else {
            Value::Union(1, Box::new(Value::String(format!("n{n}"))))
        };
        writer
            .append_value(Value::Record(vec![
                ("id".to_owned(), Value::Long(n)),
                ("note".to_owned(), note),
                ("tags".to_owned(), Value::Array(vec![Value::Int(1)])),
            ]))
            .expect("append");
        writer.flush().expect("block");
    }
    writer.into_inner().expect("finish");
    let (info, rows) = assert_schema_parity(&input, None);
    assert_eq!(info.format, InputFormat::Avro);
    assert_eq!(names(&info), ["id", "note", "tags"]);
    assert_eq!(rows, 5);
}

#[test]
fn sqlite_lists_every_table_that_converts() {
    let (_dir, input) = target("a.sqlite");
    let database = rusqlite::Connection::open(&input).expect("database");
    database
        .execute_batch(
            "CREATE TABLE b (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT, score REAL, raw BLOB);
             INSERT INTO b (name, score, raw) VALUES ('x', 1.5, x'00ff'), (NULL, NULL, NULL), ('z', 3, NULL);
             CREATE TABLE a (only_column INTEGER);
             INSERT INTO a VALUES (7);
             CREATE TABLE empty (p TEXT, q INTEGER);
             CREATE VIEW v AS SELECT name FROM b;",
        )
        .expect("fill");
    drop(database);
    let first = inspected(&input, &CsvOptions::default(), None);
    assert_eq!(first.format, InputFormat::Sqlite);
    let mut listed = first.sheet_names.clone();
    listed.sort();
    assert_eq!(listed, ["a", "b", "empty"]);
    let mut shapes = Vec::new();
    for name in &listed {
        let (info, rows) = assert_schema_parity(&input, Some(name));
        assert_eq!(info.inspected_sheet.as_deref(), Some(name.as_str()));
        assert_eq!(info.sheet_names, first.sheet_names);
        shapes.push((info.columns.len(), rows));
    }
    assert_eq!(shapes, [(1, 1), (4, 3), (2, 0)]);
}

fn check_binary_json(name: &str, bytes: &[u8], format: InputFormat) {
    let (_dir, input) = target(name);
    std::fs::write(&input, bytes).expect("write input");
    let (info, table) = assert_table_parity(&input, &CsvOptions::default(), None);
    assert_eq!(info.format, format);
    assert_eq!(names(&info), ["a", "b"]);
    assert_eq!(table.objects.len(), 2);
    assert_eq!(info.row_count, Some(2));
    assert_schema_parity(&input, None);
}

#[test]
fn msgpack_array_of_maps() {
    check_binary_json(
        "a.msgpack",
        b"\x92\x82\xa1a\x01\xa1b\xa1x\x81\xa1a\x02",
        InputFormat::Msgpack,
    );
}

#[test]
fn cbor_array_of_maps() {
    check_binary_json(
        "a.cbor",
        b"\x82\xa2\x61a\x01\x61b\x61x\xa1\x61a\x02",
        InputFormat::Cbor,
    );
}

#[test]
fn bson_concatenated_documents() {
    check_binary_json(
        "a.bson",
        b"\x15\0\0\0\x10a\0\x01\0\0\0\x02b\0\x02\0\0\0x\0\0\x0c\0\0\0\x10a\0\x02\0\0\0\0",
        InputFormat::Bson,
    );
}
