use crate::common;
use crate::common::ipc_file::ipc_file;
use crate::common::options::options_for;

use apache_avro::types::Value as AvroValue;
use apache_avro::{Schema as AvroSchema, Writer as AvroWriter};
use arrow::array::{
    ArrayRef, Int64Array, MapBuilder, RecordBatch, StringBuilder, StructArray, StructBuilder,
};
use arrow::buffer::NullBuffer;
use arrow::datatypes::{DataType, Fields, SchemaRef};
use common::write_file;
use iqleb_core::{convert, default_output_format, default_output_path, ConvertReport, InputFormat};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn note_for(columns: &str) -> String {
    format!(
        "Wrote empty objects ({{}}) in {columns} as JSON text — Parquet can't store an object \
         with no fields."
    )
}

fn convert_by_default(input: &Path) -> (PathBuf, ConvertReport) {
    let to = default_output_format(InputFormat::from_path(input).unwrap());
    let output = default_output_path(input, to);
    let options = options_for(to);
    let report = convert(input, &output, &options, |_| {}).expect("conversion should succeed");
    (output, report)
}

fn parquet_schema(path: &Path) -> SchemaRef {
    ParquetRecordBatchReaderBuilder::try_new(std::fs::File::open(path).unwrap())
        .unwrap()
        .schema()
        .clone()
}

fn parquet_rows(path: &Path) -> Vec<Value> {
    let reader = ParquetRecordBatchReaderBuilder::try_new(std::fs::File::open(path).unwrap())
        .unwrap()
        .build()
        .unwrap();
    let mut writer: arrow::json::ArrayWriter<Vec<u8>> = arrow::json::WriterBuilder::new()
        .with_explicit_nulls(true)
        .build(Vec::new());
    for batch in reader {
        writer.write(&batch.unwrap()).unwrap();
    }
    writer.finish().unwrap();
    serde_json::from_slice(&writer.into_inner()).unwrap()
}

fn write_arrow(path: &Path, batch: &RecordBatch) {
    std::fs::write(path, ipc_file(batch)).unwrap();
}

#[test]
fn a_json_column_of_empty_objects_converts_to_parquet_as_json_text() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "events.json",
        r#"[{"id": 1, "meta": {}}, {"id": 2, "meta": {}}]"#,
    );
    let (output, report) = convert_by_default(&input);

    assert_eq!(output, dir.path().join("events.parquet"));
    assert_eq!(report.notes, [note_for("column 'meta'")]);
    assert_eq!(
        parquet_schema(&output).field(1).data_type(),
        &DataType::Utf8
    );
    assert_eq!(
        parquet_rows(&output),
        [
            json!({"id": 1, "meta": "{}"}),
            json!({"id": 2, "meta": "{}"})
        ]
    );
}

#[test]
fn empty_and_null_jsonl_objects_convert_to_parquet_as_json_text_and_null() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "events.jsonl",
        "{\"id\": 1, \"meta\": {}}\n{\"id\": 2, \"meta\": null}\n",
    );
    let (output, report) = convert_by_default(&input);

    assert_eq!(report.notes, [note_for("column 'meta'")]);
    let rows = parquet_rows(&output);
    assert_eq!(rows[0]["meta"], json!("{}"));
    assert_eq!(rows[1]["meta"], Value::Null);
}

#[test]
fn an_empty_object_inside_a_struct_becomes_a_json_text_field() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "nested.json",
        r#"[{"id": 1, "meta": {"tags": {}}}]"#,
    );
    let (output, report) = convert_by_default(&input);

    assert_eq!(report.notes, [note_for("column 'meta.tags'")]);
    let DataType::Struct(fields) = parquet_schema(&output).field(1).data_type().clone() else {
        panic!("meta should stay a struct");
    };
    assert_eq!(fields[0].name(), "tags");
    assert_eq!(fields[0].data_type(), &DataType::Utf8);
    assert_eq!(
        parquet_rows(&output),
        [json!({"id": 1, "meta": {"tags": "{}"}})]
    );
}

#[test]
fn empty_objects_inside_a_list_become_json_text_elements() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "items.json",
        r#"[{"id": 1, "items": [{}, null, {}]}, {"id": 2, "items": []}, {"id": 3, "items": null}]"#,
    );
    let (output, report) = convert_by_default(&input);

    assert_eq!(report.notes, [note_for("column 'items'")]);
    let DataType::List(item) = parquet_schema(&output).field(1).data_type().clone() else {
        panic!("items should stay a list");
    };
    assert_eq!(item.data_type(), &DataType::Utf8);
    assert_eq!(
        parquet_rows(&output),
        [
            json!({"id": 1, "items": ["{}", null, "{}"]}),
            json!({"id": 2, "items": []}),
            json!({"id": 3, "items": null}),
        ]
    );
}

#[test]
fn one_note_names_every_column_of_empty_objects() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "export.json",
        r#"[{"meta": {}, "id": 1, "extra": {"tags": {}, "n": 2}}]"#,
    );
    let (output, report) = convert_by_default(&input);

    assert_eq!(report.notes, [note_for("columns 'meta', 'extra.tags'")]);
    assert_eq!(
        parquet_rows(&output),
        [json!({"meta": "{}", "id": 1, "extra": {"tags": "{}", "n": 2}})]
    );
}

#[test]
fn a_wrapped_export_keeps_its_wrapper_note_next_to_the_empty_object_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "wrapped.json",
        r#"{"data": [{"id": 1, "meta": {}}]}"#,
    );
    let (_, report) = convert_by_default(&input);

    assert_eq!(report.notes.len(), 2, "{:?}", report.notes);
    assert!(report.notes[0].contains("'data'"), "{:?}", report.notes);
    assert_eq!(report.notes[1], note_for("column 'meta'"));
}

#[test]
fn a_column_with_one_non_empty_object_stays_a_parquet_struct_with_the_members_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "mixed.json",
        r#"[{"id": 1, "meta": {}}, {"id": 2, "meta": {"k": 1}}]"#,
    );
    let (output, report) = convert_by_default(&input);

    assert_eq!(
        report.notes,
        ["Lost detail in columns: meta nested -> members missing from some objects are written as null"]
    );
    let DataType::Struct(fields) = parquet_schema(&output).field(1).data_type().clone() else {
        panic!("meta should stay a struct");
    };
    assert_eq!(fields.len(), 1);
    assert_eq!(
        parquet_rows(&output),
        [
            json!({"id": 1, "meta": {"k": null}}),
            json!({"id": 2, "meta": {"k": 1}})
        ]
    );
}

#[test]
fn an_arrow_struct_with_no_fields_converts_to_parquet_as_json_text() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("events.arrow");
    let meta = StructArray::new_empty_fields(2, Some(NullBuffer::from(vec![true, false])));
    let batch = RecordBatch::try_from_iter(vec![
        ("id", Arc::new(Int64Array::from(vec![1, 2])) as ArrayRef),
        ("meta", Arc::new(meta) as ArrayRef),
    ])
    .unwrap();
    write_arrow(&input, &batch);
    let (output, report) = convert_by_default(&input);

    assert_eq!(output, dir.path().join("events.parquet"));
    assert_eq!(report.notes, [note_for("column 'meta'")]);
    assert_eq!(
        parquet_rows(&output),
        [
            json!({"id": 1, "meta": "{}"}),
            json!({"id": 2, "meta": null})
        ]
    );
}

#[test]
fn an_arrow_map_of_structs_with_no_fields_keeps_its_keys_with_json_text_values() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("attrs.arrow");
    let mut attrs = MapBuilder::new(
        None,
        StringBuilder::new(),
        StructBuilder::new(Fields::empty(), Vec::new()),
    );
    attrs.keys().append_value("seen");
    attrs.values().append(true);
    attrs.keys().append_value("flagged");
    attrs.values().append(false);
    attrs.append(true).unwrap();
    attrs.append(false).unwrap();
    let batch =
        RecordBatch::try_from_iter(vec![("attrs", Arc::new(attrs.finish()) as ArrayRef)]).unwrap();
    write_arrow(&input, &batch);
    let (output, report) = convert_by_default(&input);

    assert_eq!(report.notes, [note_for("column 'attrs'")]);
    let DataType::Map(entries, _) = parquet_schema(&output).field(0).data_type().clone() else {
        panic!("attrs should stay a map");
    };
    let DataType::Struct(key_value) = entries.data_type() else {
        panic!("map entries are a struct");
    };
    assert_eq!(key_value[1].data_type(), &DataType::Utf8);
    assert_eq!(
        parquet_rows(&output),
        [
            json!({"attrs": {"seen": "{}", "flagged": null}}),
            json!({"attrs": null})
        ]
    );
}

#[test]
fn an_avro_record_with_no_fields_converts_to_parquet_as_json_text() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("events.avro");
    let schema = AvroSchema::parse_str(
        r#"{"type": "record", "name": "event", "fields": [
            {"name": "id", "type": "long"},
            {"name": "meta", "type": {"type": "record", "name": "meta", "fields": []}}
        ]}"#,
    )
    .unwrap();
    let mut writer = AvroWriter::new(&schema, std::fs::File::create(&input).unwrap()).unwrap();
    writer
        .append_value(AvroValue::Record(vec![
            ("id".to_string(), AvroValue::Long(1)),
            ("meta".to_string(), AvroValue::Record(Vec::new())),
        ]))
        .unwrap();
    writer.flush().unwrap();
    drop(writer);
    let (output, report) = convert_by_default(&input);

    assert_eq!(output, dir.path().join("events.parquet"));
    assert_eq!(report.notes, [note_for("column 'meta'")]);
    assert_eq!(parquet_rows(&output), [json!({"id": 1, "meta": "{}"})]);
}
