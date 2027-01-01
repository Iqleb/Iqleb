use crate::common;
use common::{convert_to, inspect};
use iqleb_core::OutputFormat;
use parquet::data_type::{FixedLenByteArray, FixedLenByteArrayType, Int64Type};
use parquet::file::metadata::KeyValue;
use parquet::file::properties::WriterProperties;
use parquet::file::writer::SerializedFileWriter;
use parquet::schema::parser::parse_message_type;
use serde_json::Value;
use std::fs::File;
use std::path::Path;
use std::sync::Arc;

pub(super) const PERIODS: [([u32; 3], &str); 4] = [
    ([12, 0, 0], "P1Y"),
    ([1, 2, 3_000], "P1M2DT3S"),
    ([3, 0, 0], "P3M"),
    ([0, 0, 129_600_000], "PT36H"),
];

pub(super) const PARQUET_INTERVALS: &str =
    "message m { required int64 id; optional fixed_len_byte_array(12) iv (INTERVAL); }";

pub(super) fn periods_with_a_null() -> Vec<Option<[u32; 3]>> {
    PERIODS
        .iter()
        .map(|(parts, _)| Some(*parts))
        .chain([None])
        .collect()
}

pub(super) fn texts_with_a_null() -> Vec<Option<String>> {
    PERIODS
        .iter()
        .map(|(_, text)| Some(text.to_string()))
        .chain([None])
        .collect()
}

pub(super) fn owned(texts: &[Option<&str>]) -> Vec<Option<String>> {
    texts.iter().map(|text| text.map(str::to_string)).collect()
}

pub(super) fn write_parquet(
    path: &Path,
    message: &str,
    row_groups: &[&[Option<[u32; 3]>]],
    metadata: Option<Vec<KeyValue>>,
) {
    let schema = Arc::new(parse_message_type(message).unwrap());
    let properties = Arc::new(
        WriterProperties::builder()
            .set_key_value_metadata(metadata)
            .build(),
    );
    let mut writer =
        SerializedFileWriter::new(File::create(path).unwrap(), schema, properties).unwrap();
    let mut next_id = 1;
    for periods in row_groups {
        let mut row_group = writer.next_row_group().unwrap();
        let ids: Vec<i64> = (next_id..next_id + periods.len() as i64).collect();
        next_id += periods.len() as i64;
        let mut column = row_group.next_column().unwrap().unwrap();
        column
            .typed::<Int64Type>()
            .write_batch(&ids, None, None)
            .unwrap();
        column.close().unwrap();
        let values: Vec<FixedLenByteArray> = periods
            .iter()
            .flatten()
            .map(|parts| FixedLenByteArray::from(parts.map(u32::to_le_bytes).concat()))
            .collect();
        let levels: Vec<i16> = periods.iter().map(|p| i16::from(p.is_some())).collect();
        let mut column = row_group.next_column().unwrap().unwrap();
        column
            .typed::<FixedLenByteArrayType>()
            .write_batch(&values, Some(&levels), None)
            .unwrap();
        column.close().unwrap();
        row_group.close().unwrap();
    }
    writer.close().unwrap();
}

pub(super) fn jsonl_rows(path: &Path) -> Vec<Value> {
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

pub(super) fn column_texts(path: &Path, column: &str) -> Vec<Option<String>> {
    let jsonl = convert_to(path, OutputFormat::Jsonl);
    jsonl_rows(&jsonl)
        .iter()
        .map(|row| row[column].as_str().map(str::to_string))
        .collect()
}

pub(super) fn sample_column(path: &Path, column: usize) -> Vec<Option<String>> {
    inspect(path)
        .sample
        .into_iter()
        .map(|row| row[column].clone())
        .collect()
}
