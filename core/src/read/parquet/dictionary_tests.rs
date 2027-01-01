use std::sync::Arc;

use arrow::array::{
    ArrayRef, BinaryArray, BooleanArray, Int64Array, LargeBinaryArray, LargeStringArray,
    RecordBatch, StringArray,
};
use arrow::datatypes::{DataType, Field, Schema};
use bytes::Bytes;
use parquet::arrow::arrow_reader::{ArrowReaderMetadata, ArrowReaderOptions};
use parquet::arrow::ArrowWriter;
use parquet::file::properties::WriterProperties;

use super::dictionaries::{
    aligned_rows, exact_path, exceeds_charge, widest_plain_value, widest_row_bytes,
};
use super::schema::dictionary_hinted;
use crate::read::parquet_flagged::FlaggedFile;
use crate::read::BATCH_SIZE;

fn plain(values: &[&[u8]]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| {
            let mut entry = (value.len() as u32).to_le_bytes().to_vec();
            entry.extend_from_slice(value);
            entry
        })
        .collect()
}

fn metadata_of(rows: usize, with_text: bool) -> ArrowReaderMetadata {
    let numbers: ArrayRef = Arc::new(Int64Array::from(vec![7; rows]));
    let mut fields = vec![Field::new("n", DataType::Int64, false)];
    let mut columns = vec![numbers];
    if with_text {
        fields.push(Field::new("c", DataType::Utf8, false));
        columns.push(Arc::new(StringArray::from(vec!["abc"; rows])));
    }
    let schema = Arc::new(Schema::new(fields));
    let batch = RecordBatch::try_new(schema.clone(), columns).unwrap();
    let mut bytes = Vec::new();
    let mut writer = ArrowWriter::try_new(&mut bytes, schema, None).unwrap();
    writer.write(&batch).unwrap();
    writer.close().unwrap();
    ArrowReaderMetadata::load(&Bytes::from(bytes), ArrowReaderOptions::new()).unwrap()
}

#[test]
fn a_batch_is_charged_exactly_when_the_widest_row_times_the_batch_size_passes_the_limit() {
    let limit = 8192 * BATCH_SIZE as u64;
    assert!(!exceeds_charge(8192, limit));
    assert!(exceeds_charge(8193, limit));
    assert!(!exceeds_charge(0, 0));
    assert!(exceeds_charge(u64::MAX, u64::MAX - 1));
}

#[test]
fn the_widest_plain_value_is_the_longest_length_prefix() {
    assert_eq!(widest_plain_value(&plain(&[b"ab", b"abcdef", b""])), 6);
    assert_eq!(widest_plain_value(&[]), 0);
}

#[test]
fn a_cut_or_overrunning_plain_page_is_charged_at_its_whole_length() {
    let mut cut = plain(&[b"abcdef"]);
    cut.truncate(7);
    assert_eq!(widest_plain_value(&cut), 7);
    assert_eq!(widest_plain_value(&[1, 0]), 2);
    assert_eq!(widest_plain_value(&[255, 255, 255, 255, 1]), 5);
}

#[test]
fn only_text_columns_are_read_as_dictionaries() {
    let hinted = dictionary_hinted(&metadata_of(100, true)).expect("a text column is hinted");
    assert_eq!(hinted.schema().field(0).data_type(), &DataType::Int64);
    assert!(matches!(
        hinted.schema().field(1).data_type(),
        DataType::Dictionary(..)
    ));
    assert!(dictionary_hinted(&metadata_of(100, false)).is_none());
}

fn text_file(
    dir: &std::path::Path,
    groups: &[(&str, &str)],
    group_rows: usize,
) -> (std::path::PathBuf, ArrowReaderMetadata) {
    let rows = groups.len() * group_rows;
    let first: Vec<&str> = (0..rows).map(|row| groups[row / group_rows].0).collect();
    let second: Vec<&str> = (0..rows).map(|row| groups[row / group_rows].1).collect();
    let schema = Arc::new(Schema::new(vec![
        Field::new("a", DataType::Utf8, false),
        Field::new("b", DataType::Utf8, false),
        Field::new("n", DataType::Int64, false),
    ]));
    let columns: Vec<ArrayRef> = vec![
        Arc::new(StringArray::from(first)),
        Arc::new(StringArray::from(second)),
        Arc::new(Int64Array::from(vec![7i64; rows])),
    ];
    let batch = RecordBatch::try_new(schema.clone(), columns).unwrap();
    let props = WriterProperties::builder()
        .set_max_row_group_row_count(Some(group_rows))
        .build();
    let path = dir.join("text.parquet");
    let mut writer =
        ArrowWriter::try_new(std::fs::File::create(&path).unwrap(), schema, Some(props)).unwrap();
    writer.write(&batch).unwrap();
    writer.close().unwrap();
    let metadata = ArrowReaderMetadata::load(
        &std::fs::File::open(&path).unwrap(),
        ArrowReaderOptions::new(),
    )
    .unwrap();
    (path, metadata)
}

fn flagged(path: &std::path::Path) -> FlaggedFile {
    FlaggedFile::new(std::fs::File::open(path).unwrap(), Vec::new())
}

#[test]
fn the_widest_values_of_every_text_column_are_summed_across_columns() {
    let dir = tempfile::tempdir().unwrap();
    let (path, metadata) = text_file(
        dir.path(),
        &[("aaaaaaaaaa", "b"), ("c", &"d".repeat(20))],
        4,
    );
    assert_eq!(
        widest_row_bytes(flagged(&path), metadata.metadata()),
        10 + 20
    );
}

#[test]
fn the_widest_value_of_a_column_is_taken_across_row_groups() {
    let dir = tempfile::tempdir().unwrap();
    let long = "e".repeat(12);
    let (path, metadata) = text_file(dir.path(), &[(&long, "x"), ("fffffff", "x")], 4);
    assert_eq!(metadata.metadata().num_row_groups(), 2);
    assert_eq!(
        widest_row_bytes(flagged(&path), metadata.metadata()),
        12 + 1
    );
    let (path, metadata) = text_file(dir.path(), &[("fffffff", "x"), (&long, "x")], 4);
    assert_eq!(
        widest_row_bytes(flagged(&path), metadata.metadata()),
        12 + 1
    );
}

#[test]
fn the_exact_path_is_taken_only_when_the_widest_row_could_exceed_the_limit() {
    let dir = tempfile::tempdir().unwrap();
    let (path, metadata) = text_file(
        dir.path(),
        &[("aaaaaaaaaa", "b"), ("c", &"d".repeat(20))],
        4,
    );
    let at = 30 * BATCH_SIZE as u64;
    assert!(exact_path(flagged(&path), &metadata, at).is_none());
    assert!(exact_path(flagged(&path), &metadata, at - 1).is_some());
}

#[test]
fn every_text_type_is_read_as_a_dictionary_and_other_types_are_not() {
    let schema = Arc::new(Schema::new(vec![
        Field::new("u", DataType::Utf8, false),
        Field::new("lu", DataType::LargeUtf8, false),
        Field::new("b", DataType::Binary, false),
        Field::new("lb", DataType::LargeBinary, false),
        Field::new("flag", DataType::Boolean, false),
        Field::new("n", DataType::Int64, false),
    ]));
    let columns: Vec<ArrayRef> = vec![
        Arc::new(StringArray::from(vec!["a"])),
        Arc::new(LargeStringArray::from(vec!["a"])),
        Arc::new(BinaryArray::from_vec(vec![b"a"])),
        Arc::new(LargeBinaryArray::from_vec(vec![b"a"])),
        Arc::new(BooleanArray::from(vec![true])),
        Arc::new(Int64Array::from(vec![1])),
    ];
    let batch = RecordBatch::try_new(schema.clone(), columns).unwrap();
    let mut bytes = Vec::new();
    let mut writer = ArrowWriter::try_new(&mut bytes, schema, None).unwrap();
    writer.write(&batch).unwrap();
    writer.close().unwrap();
    let metadata =
        ArrowReaderMetadata::load(&Bytes::from(bytes), ArrowReaderOptions::new()).unwrap();
    let hinted = dictionary_hinted(&metadata).unwrap();
    let kinds: Vec<bool> = hinted
        .schema()
        .fields()
        .iter()
        .map(|field| matches!(field.data_type(), DataType::Dictionary(..)))
        .collect();
    assert_eq!(kinds, vec![true, true, true, true, false, false]);
}

#[test]
fn a_counted_batch_keeps_to_whole_blocks() {
    assert_eq!(aligned_rows(1000, Some(4096)), 512);
    assert_eq!(aligned_rows(4096, Some(1)), 1);
    assert_eq!(aligned_rows(1000, None), 1000);
}
