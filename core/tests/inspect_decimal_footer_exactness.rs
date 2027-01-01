use crate::common::parquet_footer::{parquet_bytes, rewrite_statistics};
use arrow::array::{ArrayRef, Decimal128Array, StringArray};
use arrow::datatypes::{DataType, Field, Schema};
use arrow::record_batch::RecordBatch;
use iqleb_core::{inspect, Inspection, StatsSource};
use parquet::data_type::{ByteArray, FixedLenByteArray};
use parquet::file::statistics::{Statistics, ValueStatistics};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn without_exact_flags(path: &Path, stats: Vec<Statistics>) {
    rewrite_statistics(path, |_, column| Some(stats[column].clone()));
}

fn hundredths(rows: usize) -> Vec<i128> {
    (0..rows as i128).map(|i| i - rows as i128 / 2).collect()
}

fn fixed(value: i128, width: usize) -> FixedLenByteArray {
    ByteArray::from(value.to_be_bytes()[16 - width..].to_vec()).into()
}

fn inexact<T>(min: T, max: T, deprecated: bool) -> ValueStatistics<T> {
    ValueStatistics::new(Some(min), Some(max), None, Some(0), deprecated)
        .with_min_is_exact(false)
        .with_max_is_exact(false)
}

fn polars_like(dir: &Path, rows: usize) -> PathBuf {
    flagless(dir, rows, false)
}

fn flagless(dir: &Path, rows: usize, deprecated: bool) -> PathBuf {
    let values = hundredths(rows);
    let decimal = |precision: u8, scale: i8| -> ArrayRef {
        let factor = if scale == 6 { 10_000 } else { 1 };
        Arc::new(
            Decimal128Array::from(values.iter().map(|v| v * factor).collect::<Vec<_>>())
                .with_precision_and_scale(precision, scale)
                .unwrap(),
        )
    };
    let text: ArrayRef = Arc::new(StringArray::from_iter_values(
        values.iter().map(|v| format!("v{:06}", v + 100_000)),
    ));
    let columns = [
        ("d10", 10, 2),
        ("d18", 18, 2),
        ("d19", 19, 2),
        ("d38", 38, 6),
    ];
    let mut fields: Vec<Field> = columns
        .iter()
        .map(|(name, p, s)| Field::new(*name, DataType::Decimal128(*p, *s), false))
        .collect();
    fields.push(Field::new("s", DataType::Utf8, false));
    let schema = Arc::new(Schema::new(fields));
    let mut arrays: Vec<ArrayRef> = columns.iter().map(|(_, p, s)| decimal(*p, *s)).collect();
    arrays.push(text);
    let path = dir.join("polars_like.parquet");
    let batch = RecordBatch::try_new(schema, arrays).unwrap();
    std::fs::write(&path, parquet_bytes(&batch, None)).unwrap();
    let (low, high) = (values[0], values[rows - 1]);
    let scaled = |value: i128, factor: i128| value * factor;
    without_exact_flags(
        &path,
        vec![
            Statistics::Int64(inexact(low as i64, high as i64, deprecated)),
            Statistics::Int64(inexact(low as i64, high as i64, deprecated)),
            Statistics::FixedLenByteArray(inexact(fixed(low, 9), fixed(high, 9), deprecated)),
            Statistics::FixedLenByteArray(inexact(
                fixed(scaled(low, 10_000), 16),
                fixed(scaled(high, 10_000), 16),
                deprecated,
            )),
            Statistics::ByteArray(inexact(
                ByteArray::from(format!("v{:06}", low + 100_000).into_bytes()),
                ByteArray::from(format!("v{:06}", high + 100_000).into_bytes()),
                deprecated,
            )),
        ],
    );
    path
}

fn extremes(info: &Inspection, name: &str) -> (Option<String>, Option<String>) {
    let stats = &info.columns.iter().find(|c| c.name == name).unwrap().stats;
    (stats.min.clone(), stats.max.clone())
}

fn pair(min: &str, max: &str) -> (Option<String>, Option<String>) {
    (Some(min.to_owned()), Some(max.to_owned()))
}

#[test]
fn a_fixed_length_decimal_keeps_its_footer_extremes_without_exact_flags_in_a_large_file() {
    let dir = tempfile::tempdir().unwrap();
    let info = inspect(&polars_like(dir.path(), 9_000), None).unwrap();

    assert_eq!(info.stats_scope.source, StatsSource::Metadata);
    assert_eq!(extremes(&info, "d10"), pair("-45.00", "44.99"));
    assert_eq!(extremes(&info, "d18"), pair("-45.00", "44.99"));
    assert_eq!(extremes(&info, "d19"), pair("-45.00", "44.99"));
    assert_eq!(extremes(&info, "d38"), pair("-45.000000", "44.990000"));
}

#[test]
fn a_string_column_without_exact_flags_is_scanned_for_its_extremes_in_a_large_file() {
    let dir = tempfile::tempdir().unwrap();
    let info = inspect(&polars_like(dir.path(), 9_000), None).unwrap();

    assert_eq!(info.stats_scope.source, StatsSource::Metadata);
    assert_eq!(extremes(&info, "s"), pair("v095500", "v104499"));
    assert_eq!(info.stats_scope.gaps.unwrap().scanned, vec!["s".to_owned()]);
    assert_eq!(
        info.columns
            .iter()
            .find(|c| c.name == "s")
            .unwrap()
            .stats
            .null_count,
        Some(0)
    );
}

#[test]
fn a_small_file_without_exact_flags_scans_its_string_and_shows_every_decimal() {
    let dir = tempfile::tempdir().unwrap();
    let info = inspect(&polars_like(dir.path(), 100), None).unwrap();

    assert_eq!(info.stats_scope.source, StatsSource::Scan);
    assert_eq!(extremes(&info, "d38"), pair("-0.500000", "0.490000"));
    assert_eq!(extremes(&info, "s"), pair("v099950", "v100049"));
}

#[test]
fn a_fixed_length_decimal_keeps_its_deprecated_only_footer_extremes_in_a_large_file() {
    let dir = tempfile::tempdir().unwrap();
    let info = inspect(&flagless(dir.path(), 9_000, true), None).unwrap();

    assert_eq!(info.stats_scope.source, StatsSource::Metadata);
    assert_eq!(extremes(&info, "d19"), pair("-45.00", "44.99"));
    assert_eq!(extremes(&info, "d38"), pair("-45.000000", "44.990000"));
}
