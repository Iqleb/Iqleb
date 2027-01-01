use crate::common;
pub(super) use crate::common::ipc_file::ipc_bytes;
use arrow::ipc::reader::FileReader;
use common::convert_to;
use iqleb_core::OutputFormat;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use std::path::Path;

pub(super) fn arrow_schema(path: &Path) -> arrow::datatypes::SchemaRef {
    let file = std::fs::File::open(path).expect("open arrow file");
    FileReader::try_new(file, None)
        .expect("read arrow ipc footer")
        .schema()
}

pub(super) fn integer(row: usize, column: usize) -> i64 {
    ((row * 31 + column) % 1000) as i64
}

pub(crate) fn parquet_rows(path: &Path) -> i64 {
    ParquetRecordBatchReaderBuilder::try_new(std::fs::File::open(path).unwrap())
        .unwrap()
        .metadata()
        .file_metadata()
        .num_rows()
}

pub(crate) fn footer_range(data: &[u8]) -> std::ops::Range<usize> {
    let tail = data.len() - 10;
    let length = i32::from_le_bytes(data[tail..tail + 4].try_into().unwrap()) as usize;
    tail - length..tail
}

pub(super) fn jsonl_cells(path: &Path, column: &str) -> Vec<serde_json::Value> {
    std::fs::read_to_string(convert_to(path, OutputFormat::Jsonl))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap()[column].clone())
        .collect()
}

pub(super) fn metadata(pairs: &[(&str, &str)]) -> std::collections::HashMap<String, String> {
    pairs
        .iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect()
}
