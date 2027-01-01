use arrow::array::{
    ArrayRef, Float64Array, LargeStringArray, RecordBatch, StringArray, StringViewArray,
    UInt32Array,
};
use arrow::datatypes::{DataType, Field, Schema};
use parquet::arrow::arrow_reader::{ArrowReaderMetadata, ArrowReaderOptions};
use parquet::arrow::ArrowWriter;
use parquet::file::properties::{EnabledStatistics, WriterProperties};
use std::fs::File;
use std::path::PathBuf;
use std::sync::Arc;

use super::scan::{column_bytes, scan_extremes, within_budget};
use super::{answered_within, LeftOutReason};

fn text_file(dir: &std::path::Path, groups: &[Vec<Option<String>>]) -> PathBuf {
    let schema = Arc::new(Schema::new(vec![
        Field::new("a", DataType::Utf8, true),
        Field::new("b", DataType::Utf8, true),
        Field::new("c", DataType::Utf8, true),
    ]));
    let path = dir.join("text.parquet");
    let properties = WriterProperties::builder()
        .set_statistics_enabled(EnabledStatistics::Chunk)
        .set_statistics_truncate_length(Some(2))
        .set_max_row_group_row_count(Some(1_000_000))
        .build();
    let mut writer = ArrowWriter::try_new(
        File::create(&path).unwrap(),
        schema.clone(),
        Some(properties),
    )
    .unwrap();
    for group in groups {
        let a: ArrayRef = Arc::new(StringArray::from(group.clone()));
        let b: ArrayRef = Arc::new(StringArray::from(group.clone()));
        let c: ArrayRef = Arc::new(StringArray::from(group.clone()));
        writer
            .write(&RecordBatch::try_new(schema.clone(), vec![a, b, c]).unwrap())
            .unwrap();
        writer.flush().unwrap();
    }
    writer.close().unwrap();
    path
}

fn loaded(path: &std::path::Path) -> ArrowReaderMetadata {
    ArrowReaderMetadata::load(&File::open(path).unwrap(), ArrowReaderOptions::new()).unwrap()
}

fn some(values: &[&str]) -> Vec<Option<String>> {
    values.iter().map(|v| Some((*v).to_owned())).collect()
}

#[test]
fn the_budget_admits_a_column_at_the_limit_and_refuses_one_byte_more() {
    assert!(within_budget(0, 100, 100));
    assert!(!within_budget(0, 101, 100));
    assert!(within_budget(40, 60, 100));
    assert!(!within_budget(40, 61, 100));
    assert!(!within_budget(u64::MAX, 1, u64::MAX));
}

#[test]
fn a_scan_takes_the_smallest_and_largest_value_over_row_groups_and_skips_nulls() {
    let dir = tempfile::tempdir().unwrap();
    let path = text_file(
        dir.path(),
        &[
            vec![Some("m".into()), None, Some("q".into())],
            some(&["b", "zz"]),
            vec![None, None],
        ],
    );
    let found = scan_extremes(File::open(&path).unwrap(), loaded(&path), &[1, 0]).unwrap();
    let expected = (Some("b".to_owned()), Some("zz".to_owned()));
    assert_eq!(found, vec![expected.clone(), expected]);
}

#[test]
fn a_scan_of_a_column_that_is_null_throughout_finds_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = text_file(dir.path(), &[vec![None, None]]);
    let found = scan_extremes(File::open(&path).unwrap(), loaded(&path), &[0]).unwrap();
    assert_eq!(found, vec![(None, None)]);
}

fn numbered(range: std::ops::Range<usize>) -> Vec<Option<String>> {
    range.map(|i| Some(format!("{i:05}"))).collect()
}

fn answer_with(budget: u64) -> Option<(Vec<crate::ColumnStats>, Option<crate::StatsGaps>)> {
    let dir = tempfile::tempdir().unwrap();
    let path = text_file(dir.path(), &[numbered(0..5_000), numbered(5_000..9_000)]);
    let metadata = loaded(&path);
    let schema = metadata.schema().clone();
    answered_within(&path, &metadata, Vec::new(), &schema, &schema, budget)
}

fn both_columns_bytes() -> u64 {
    let dir = tempfile::tempdir().unwrap();
    let path = text_file(dir.path(), &[numbered(0..5_000), numbered(5_000..9_000)]);
    let metadata = loaded(&path);
    column_bytes(&metadata, 0) + column_bytes(&metadata, 1) + column_bytes(&metadata, 2)
}

#[test]
fn columns_with_truncated_footer_statistics_are_scanned_when_their_bytes_equal_the_budget() {
    let (columns, gaps) = answer_with(both_columns_bytes()).unwrap();
    let gaps = gaps.unwrap();
    assert_eq!(
        gaps.scanned,
        vec!["a".to_owned(), "b".to_owned(), "c".to_owned()]
    );
    assert!(gaps.left_out.is_empty());
    assert_eq!(columns[0].min.as_deref(), Some("00000"));
    assert_eq!(columns[1].max.as_deref(), Some("08999"));
}

#[test]
fn the_last_column_is_left_out_when_its_bytes_exceed_the_budget_by_one() {
    let (columns, gaps) = answer_with(both_columns_bytes() - 1).unwrap();
    let gaps = gaps.unwrap();
    assert_eq!(gaps.scanned, vec!["a".to_owned(), "b".to_owned()]);
    assert_eq!(gaps.left_out.len(), 1);
    assert_eq!(gaps.left_out[0].column, "c");
    assert_eq!(gaps.left_out[0].reason, LeftOutReason::ScanLimit);
    assert_eq!(columns[1].max.as_deref(), Some("08999"));
    assert_eq!(
        (columns[2].min.as_deref(), columns[2].max.as_deref()),
        (None, None)
    );
}

fn assert_text_type_scanned(data_type: DataType, values: ArrayRef) {
    let dir = tempfile::tempdir().unwrap();
    let schema = Arc::new(Schema::new(vec![Field::new("t", data_type, true)]));
    let path = dir.path().join("typed.parquet");
    let properties = WriterProperties::builder()
        .set_statistics_truncate_length(Some(2))
        .build();
    let mut writer = ArrowWriter::try_new(
        File::create(&path).unwrap(),
        schema.clone(),
        Some(properties),
    )
    .unwrap();
    writer
        .write(&RecordBatch::try_new(schema, vec![values]).unwrap())
        .unwrap();
    writer.close().unwrap();
    let metadata = loaded(&path);
    let normalized = Schema::new(vec![Field::new("t", DataType::Utf8, true)]);
    let (columns, gaps) = answered_within(
        &path,
        &metadata,
        Vec::new(),
        metadata.schema(),
        &normalized,
        u64::MAX,
    )
    .unwrap();
    assert_eq!(gaps.unwrap().scanned, vec!["t".to_owned()]);
    assert_eq!(columns[0].min.as_deref(), Some("00000"));
    assert_eq!(columns[0].max.as_deref(), Some("08999"));
}

#[test]
fn a_large_utf8_column_is_scanned_like_a_utf8_one() {
    assert_text_type_scanned(
        DataType::LargeUtf8,
        Arc::new(LargeStringArray::from(numbered(0..9_000))),
    );
}

#[test]
fn a_utf8_view_column_is_scanned_like_a_utf8_one() {
    assert_text_type_scanned(
        DataType::Utf8View,
        Arc::new(StringViewArray::from(numbered(0..9_000))),
    );
}

#[test]
fn a_scan_that_cannot_read_the_file_leaves_the_column_out_as_failed() {
    let dir = tempfile::tempdir().unwrap();
    let path = text_file(dir.path(), &[numbered(0..5_000), numbered(5_000..9_000)]);
    let metadata = loaded(&path);
    let schema = metadata.schema().clone();
    let missing = dir.path().join("missing.parquet");
    let (columns, gaps) =
        answered_within(&missing, &metadata, Vec::new(), &schema, &schema, u64::MAX).unwrap();
    let gaps = gaps.unwrap();
    assert!(gaps.scanned.is_empty());
    assert_eq!(gaps.left_out.len(), 3);
    assert!(gaps
        .left_out
        .iter()
        .all(|left| left.reason == LeftOutReason::ScanFailed));
    assert_eq!(columns[0].max.as_deref(), None);
}

fn single_column_file(dir: &std::path::Path, values: ArrayRef) -> PathBuf {
    let schema = Arc::new(Schema::new(vec![Field::new(
        "v",
        values.data_type().clone(),
        false,
    )]));
    let path = dir.join("single.parquet");
    let mut writer =
        ArrowWriter::try_new(File::create(&path).unwrap(), schema.clone(), None).unwrap();
    writer
        .write(&RecordBatch::try_new(schema, vec![values]).unwrap())
        .unwrap();
    writer.close().unwrap();
    path
}

#[test]
fn a_float_scan_skips_nan_and_shows_a_negative_zero_minimum_as_zero() {
    let dir = tempfile::tempdir().unwrap();
    let values: Float64Array = [f64::NAN, -0.0, 2.5, f64::NAN, 1.0].into_iter().collect();
    let path = single_column_file(dir.path(), Arc::new(values));
    let found = scan_extremes(File::open(&path).unwrap(), loaded(&path), &[0]).unwrap();
    assert_eq!(
        found,
        vec![(Some("0.0".to_owned()), Some("2.5".to_owned()))]
    );
}

#[test]
fn an_unsigned_scan_orders_by_unsigned_value() {
    let dir = tempfile::tempdir().unwrap();
    let values: UInt32Array = [2_147_483_653, 7, 4_000_000_000].into_iter().collect();
    let path = single_column_file(dir.path(), Arc::new(values));
    let found = scan_extremes(File::open(&path).unwrap(), loaded(&path), &[0]).unwrap();
    assert_eq!(
        found,
        vec![(Some("7".to_owned()), Some("4000000000".to_owned()))]
    );
}

#[test]
fn an_all_nan_float_column_over_the_budget_is_left_out_as_scan_limit_and_within_it_stays_blank() {
    let dir = tempfile::tempdir().unwrap();
    let values: Float64Array = (0..9_000).map(|_| f64::NAN).collect();
    let path = single_column_file(dir.path(), Arc::new(values));
    let metadata = loaded(&path);
    let schema = metadata.schema().clone();
    let size = column_bytes(&metadata, 0);

    let (columns, gaps) =
        answered_within(&path, &metadata, Vec::new(), &schema, &schema, size - 1).unwrap();
    let left = &gaps.unwrap().left_out;
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].reason, LeftOutReason::ScanLimit);
    assert_eq!(columns[0].min, None);

    let (columns, gaps) =
        answered_within(&path, &metadata, Vec::new(), &schema, &schema, size).unwrap();
    let gaps = gaps.unwrap();
    assert_eq!(gaps.scanned, vec!["v".to_owned()]);
    assert!(gaps.left_out.is_empty());
    assert_eq!(
        (columns[0].min.clone(), columns[0].max.clone()),
        (None, None)
    );
}
