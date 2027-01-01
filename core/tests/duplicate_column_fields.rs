use arrow::array::{ArrayRef, Int64Array, RecordBatch};
use arrow::datatypes::{DataType, Field, Schema};
use iqleb_core::{convert, ConvertOptions, InputFormat, IqlebError, OutputFormat};
use parquet::arrow::ArrowWriter;
use std::sync::Arc;

fn fields_of(format: Option<InputFormat>) -> Vec<(&'static str, String)> {
    IqlebError::DuplicateColumn {
        name: "a".into(),
        format,
    }
    .fields()
}

fn refusal(file: &str, bytes: &[u8]) -> IqlebError {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join(file);
    std::fs::write(&input, bytes).unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    convert(&input, &dir.path().join("out.jsonl"), &options, |_| {})
        .expect_err("a repeated column name must be refused")
}

#[test]
fn schema_formats_send_their_name_with_the_column() {
    for (format, label) in [
        (InputFormat::Parquet, "Parquet"),
        (InputFormat::Arrow, "Arrow IPC (Feather)"),
        (InputFormat::Orc, "ORC"),
    ] {
        assert_eq!(
            fields_of(Some(format)),
            vec![("name", "a".to_string()), ("format", label.to_string())]
        );
    }
}

#[test]
fn a_duplicate_without_a_schema_format_sends_only_the_column() {
    assert_eq!(fields_of(None), vec![("name", "a".to_string())]);
}

#[test]
fn a_repeated_parquet_column_crosses_with_the_format() {
    let column: ArrayRef = Arc::new(Int64Array::from(vec![1]));
    let schema = Arc::new(Schema::new(vec![
        Field::new("a", DataType::Int64, true),
        Field::new("a", DataType::Int64, true),
    ]));
    let batch = RecordBatch::try_new(schema.clone(), vec![column.clone(), column]).unwrap();
    let mut bytes = Vec::new();
    let mut writer = ArrowWriter::try_new(&mut bytes, schema, None).unwrap();
    writer.write(&batch).unwrap();
    writer.close().unwrap();
    assert_eq!(
        refusal("dup.parquet", &bytes).fields(),
        vec![("name", "a".to_string()), ("format", "Parquet".to_string())]
    );
}

#[test]
fn a_repeated_csv_header_crosses_with_the_column_only() {
    assert_eq!(
        refusal("dup.csv", b"a,a\n1,2\n").fields(),
        vec![("name", "a".to_string())]
    );
}
