use crate::common::options::options_for;
use crate::common::parquet_footer::parquet_bytes;
use arrow::array::{ArrayRef, AsArray, RecordBatch};
use arrow::datatypes::{DataType, Field, Schema};
use iqleb_core::{convert, OutputFormat};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(super) fn write_parquet(path: &Path, columns: Vec<(&str, ArrayRef)>) {
    let batch = RecordBatch::try_from_iter(columns).unwrap();
    std::fs::write(path, parquet_bytes(&batch, None)).unwrap();
}

pub(super) fn rendered_cells(output: &Path, column: &str) -> Vec<Option<String>> {
    let batch = match output.extension().and_then(|extension| extension.to_str()) {
        Some("jsonl") => {
            return std::fs::read_to_string(output)
                .unwrap()
                .lines()
                .map(|line| {
                    match &serde_json::from_str::<serde_json::Value>(line).unwrap()[column] {
                        serde_json::Value::Null => None,
                        serde_json::Value::String(text) => Some(text.clone()),
                        nested => Some(nested.to_string()),
                    }
                })
                .collect()
        }
        Some("csv") => {
            let text = std::fs::read_to_string(output).unwrap();
            let header = text.lines().next().unwrap();
            let schema = Schema::new(
                header
                    .split(',')
                    .map(|name| Field::new(name, DataType::Utf8, true))
                    .collect::<Vec<_>>(),
            );
            arrow::csv::ReaderBuilder::new(Arc::new(schema))
                .with_header(true)
                .build(File::open(output).unwrap())
                .unwrap()
                .next()
                .unwrap()
                .unwrap()
        }
        Some("parquet") => ParquetRecordBatchReaderBuilder::try_new(File::open(output).unwrap())
            .unwrap()
            .build()
            .unwrap()
            .next()
            .unwrap()
            .unwrap(),
        other => panic!("no reader for {other:?}"),
    };
    batch
        .column_by_name(column)
        .unwrap()
        .as_string::<i32>()
        .iter()
        .map(|cell| cell.map(str::to_string))
        .collect()
}

pub(super) fn converted(input: &Path, to: OutputFormat) -> PathBuf {
    let output = input.with_file_name(format!("converted.{}", to.extension()));
    let options = options_for(to);
    convert(input, &output, &options, |_| {}).unwrap();
    output
}

pub(super) fn owned(cells: &[Option<&str>]) -> Vec<Option<String>> {
    cells.iter().map(|cell| cell.map(str::to_string)).collect()
}
