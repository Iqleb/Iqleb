use super::legacy_statistics::legacy_only_footer;
use super::support::*;
use crate::common::parquet_footer::parquet_bytes;
use arrow::array::{ArrayRef, Float64Array, UInt32Array};
use arrow::datatypes::{Field, Schema};
use arrow::record_batch::RecordBatch;
use iqleb_core::{Inspection, StatsSource};
use parquet::file::properties::WriterProperties;
use parquet::file::statistics::Statistics;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const ROWS: usize = 20_000;

fn float_value(i: usize) -> f64 {
    match i {
        i if i % 1_000 == 0 => f64::NAN,
        7 => -0.0,
        i => ((i * 7_919) % 20_011) as f64 / 8.0 - 1_000.0,
    }
}

fn float_text(value: f64) -> String {
    if value.is_nan() {
        "NaN".to_owned()
    } else {
        format!("{value:?}")
    }
}

fn write_parquet(path: &Path, columns: Vec<(&str, ArrayRef)>) {
    let schema = Arc::new(Schema::new(
        columns
            .iter()
            .map(|(name, array)| Field::new(*name, array.data_type().clone(), false))
            .collect::<Vec<_>>(),
    ));
    let batch = RecordBatch::try_new(schema, columns.into_iter().map(|c| c.1).collect()).unwrap();
    let properties = WriterProperties::builder()
        .set_max_row_group_row_count(Some(4_096))
        .build();
    std::fs::write(path, parquet_bytes(&batch, Some(properties))).unwrap();
}

fn float_file(dir: &Path) -> PathBuf {
    let mixed: Float64Array = (0..ROWS).map(float_value).collect();
    let negative_zero: Float64Array = (0..ROWS)
        .map(|i| {
            if i % 2 == 0 {
                -0.0
            } else {
                0.5 + (i % 9) as f64
            }
        })
        .collect();
    let all_nan: Float64Array = (0..ROWS).map(|_| f64::NAN).collect();
    let path = dir.join("floats.parquet");
    write_parquet(
        &path,
        vec![
            ("mixed", Arc::new(mixed)),
            ("negative_zero", Arc::new(negative_zero)),
            ("all_nan", Arc::new(all_nan)),
        ],
    );
    let blank = || Statistics::double(None, None, None, Some(0), false);
    legacy_only_footer(&path, vec![blank(), blank(), blank()]);
    path
}

fn unsigned_value(i: usize) -> u32 {
    if i == 4_001 {
        3
    } else {
        2_147_483_648 + (i as u32 * 31) % 1_000_003
    }
}

fn unsigned_file(dir: &Path) -> PathBuf {
    let values: UInt32Array = (0..ROWS).map(unsigned_value).collect();
    let path = dir.join("unsigned.parquet");
    let (min, max) = (0..ROWS)
        .map(|i| unsigned_value(i) as i32)
        .fold((i32::MAX, i32::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
    write_parquet(&path, vec![("u", Arc::new(values))]);
    legacy_only_footer(
        &path,
        vec![Statistics::int32(Some(min), Some(max), None, Some(0), true)],
    );
    path
}

fn extremes<'a>(info: &'a Inspection, name: &str) -> (Option<&'a str>, Option<&'a str>) {
    let stats = &column(info, name).stats;
    (stats.min.as_deref(), stats.max.as_deref())
}

#[test]
fn a_float_column_with_a_nan_and_no_footer_extremes_shows_the_extremes_of_the_data() {
    let dir = tempfile::tempdir().unwrap();
    let info = inspect_ok(&float_file(dir.path()));

    assert_eq!(info.stats_scope.source, StatsSource::Metadata);
    assert_eq!(info.stats_scope.rows, ROWS as u64);
    let finite: Vec<f64> = (0..ROWS).map(float_value).filter(|v| !v.is_nan()).collect();
    let lowest = finite.iter().copied().fold(f64::INFINITY, f64::min);
    let highest = finite.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    assert_eq!(
        extremes(&info, "mixed"),
        (
            Some(float_text(lowest).as_str()),
            Some(float_text(highest).as_str())
        )
    );
    assert_eq!(extremes(&info, "negative_zero"), (Some("0.0"), Some("8.5")));
    assert_eq!(extremes(&info, "all_nan"), (None, None));
    let gaps = info.stats_scope.gaps.expect("the scope names the scan");
    assert_eq!(
        gaps.scanned,
        vec![
            "mixed".to_owned(),
            "negative_zero".to_owned(),
            "all_nan".to_owned()
        ]
    );
    assert!(gaps.left_out.is_empty());
}

#[test]
fn a_legacy_unsigned_column_over_the_row_cap_shows_its_true_extremes() {
    let dir = tempfile::tempdir().unwrap();
    let info = inspect_ok(&unsigned_file(dir.path()));

    assert_eq!(info.stats_scope.source, StatsSource::Metadata);
    let highest = (0..ROWS).map(unsigned_value).max().unwrap().to_string();
    assert_eq!(extremes(&info, "u"), (Some("3"), Some(highest.as_str())));
    let gaps = info.stats_scope.gaps.expect("the scope names the scan");
    assert_eq!(gaps.scanned, vec!["u".to_owned()]);
    assert!(gaps.left_out.is_empty());
}
