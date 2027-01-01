use crate::common::parquet_footer::rewrite_statistics;
use arrow::array::{ArrayRef, Float64Array};
use arrow::compute::cast;
use arrow::datatypes::{DataType, Field, Schema};
use arrow::record_batch::RecordBatch;
use iqleb_core::{inspect, ColumnStats, Inspection, StatsSource};
use parquet::arrow::ArrowWriter;
use parquet::file::properties::{EnabledStatistics, WriterProperties};
use parquet::file::statistics::Statistics;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const NAN: f64 = f64::NAN;

fn footer_without_extremes(
    path: &Path,
    data_type: &DataType,
    nulls: &[u64],
    bounds: (Option<f64>, Option<f64>),
) {
    rewrite_statistics(path, |group, _| {
        Some(match data_type {
            DataType::Float32 => Statistics::float(
                bounds.0.map(|v| v as f32),
                bounds.1.map(|v| v as f32),
                None,
                Some(nulls[group]),
                false,
            ),
            DataType::Int64 => Statistics::int64(None, None, None, Some(nulls[group]), false),
            DataType::Float16 => {
                Statistics::fixed_len_byte_array(None, None, None, Some(nulls[group]), false)
            }
            _ => Statistics::double(bounds.0, bounds.1, None, Some(nulls[group]), false),
        })
    });
}

fn float_parquet(dir: &Path, data_type: DataType, groups: &[Vec<Option<f64>>]) -> PathBuf {
    bounded_parquet(dir, data_type, groups, (None, None))
}

fn bounded_parquet(
    dir: &Path,
    data_type: DataType,
    groups: &[Vec<Option<f64>>],
    bounds: (Option<f64>, Option<f64>),
) -> PathBuf {
    let schema = Arc::new(Schema::new(vec![Field::new("b", data_type.clone(), true)]));
    let path = dir.join("floats.parquet");
    let properties = WriterProperties::builder()
        .set_statistics_enabled(EnabledStatistics::None)
        .build();
    let mut writer = ArrowWriter::try_new(
        std::fs::File::create(&path).unwrap(),
        schema.clone(),
        Some(properties),
    )
    .unwrap();
    for group in groups {
        let doubles: ArrayRef = Arc::new(Float64Array::from(group.clone()));
        let column = cast(&doubles, &data_type).unwrap();
        writer
            .write(&RecordBatch::try_new(schema.clone(), vec![column]).unwrap())
            .unwrap();
        writer.flush().unwrap();
    }
    writer.close().unwrap();
    let nulls: Vec<u64> = groups
        .iter()
        .map(|group| group.iter().filter(|v| v.is_none()).count() as u64)
        .collect();
    footer_without_extremes(&path, &data_type, &nulls, bounds);
    path
}

fn one_group(data_type: DataType, values: Vec<Option<f64>>) -> (Inspection, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let path = float_parquet(dir.path(), data_type, &[values]);
    (inspect(&path, None).unwrap(), dir)
}

fn extremes(info: &Inspection) -> (Option<&str>, Option<&str>) {
    let stats: &ColumnStats = &info.columns[0].stats;
    (stats.min.as_deref(), stats.max.as_deref())
}

fn ramp(rows: usize) -> Vec<Option<f64>> {
    let mut values: Vec<Option<f64>> = (0..rows).map(|i| Some(i as f64 + 1.5)).collect();
    values[5] = Some(NAN);
    values
}

#[test]
fn a_small_float_column_with_nan_and_no_footer_extremes_is_scanned() {
    let (info, _dir) = one_group(DataType::Float64, vec![Some(1.5), Some(NAN), Some(3.0)]);

    assert_eq!(info.stats_scope.source, StatsSource::Scan);
    assert!(info.stats_scope.complete);
    assert_eq!(info.stats_scope.rows, 3);
    assert_eq!(extremes(&info), (Some("1.5"), Some("3.0")));
    assert_eq!(info.columns[0].stats.null_count, Some(0));
}

#[test]
fn float32_and_float16_columns_with_nan_are_scanned_too() {
    for data_type in [DataType::Float32, DataType::Float16] {
        let (info, _dir) = one_group(data_type.clone(), vec![Some(1.5), Some(NAN), Some(3.0)]);

        assert_eq!(info.stats_scope.source, StatsSource::Scan, "{data_type}");
        assert_eq!(extremes(&info), (Some("1.5"), Some("3.0")), "{data_type}");
    }
}

#[test]
fn nan_is_skipped_and_nulls_are_counted() {
    let (info, _dir) = one_group(
        DataType::Float64,
        vec![Some(1.5), Some(NAN), None, Some(3.0)],
    );

    assert_eq!(extremes(&info), (Some("1.5"), Some("3.0")));
    assert_eq!(info.columns[0].stats.null_count, Some(1));
}

#[test]
fn infinities_and_negative_zero_are_formatted_as_in_a_scan() {
    let (info, _dir) = one_group(
        DataType::Float64,
        vec![Some(f64::NEG_INFINITY), Some(NAN), Some(f64::INFINITY)],
    );
    assert_eq!(extremes(&info), (Some("-inf"), Some("inf")));

    let (info, _dir) = one_group(DataType::Float64, vec![Some(-0.0), Some(NAN), Some(2.0)]);
    assert_eq!(extremes(&info), (Some("0.0"), Some("2.0")));
}

#[test]
fn an_all_nan_column_keeps_blank_extremes() {
    let (info, _dir) = one_group(DataType::Float64, vec![Some(NAN), Some(NAN)]);

    assert_eq!(info.stats_scope.source, StatsSource::Scan);
    assert_eq!(extremes(&info), (None, None));
}

#[test]
fn an_all_null_column_is_answered_from_the_footer() {
    let (info, _dir) = one_group(DataType::Float64, vec![None, None]);

    assert_eq!(info.stats_scope.source, StatsSource::Metadata);
    assert_eq!(extremes(&info), (None, None));
    assert_eq!(info.columns[0].stats.null_count, Some(2));
    assert!(info.stats_scope.gaps.is_none());
}

#[test]
fn extremes_accumulate_over_row_groups() {
    let dir = tempfile::tempdir().unwrap();
    let path = float_parquet(
        dir.path(),
        DataType::Float64,
        &[
            vec![Some(NAN), Some(NAN)],
            vec![Some(2.0), Some(NAN)],
            vec![Some(9.0), Some(0.5)],
        ],
    );
    let info = inspect(&path, None).unwrap();

    assert_eq!(info.stats_scope.source, StatsSource::Scan);
    assert_eq!(info.stats_scope.rows, 6);
    assert_eq!(extremes(&info), (Some("0.5"), Some("9.0")));
}

#[test]
fn a_file_of_exactly_the_scan_cap_is_scanned() {
    let dir = tempfile::tempdir().unwrap();
    let path = float_parquet(dir.path(), DataType::Float64, &[ramp(8_192)]);
    let info = inspect(&path, None).unwrap();

    assert_eq!(info.stats_scope.source, StatsSource::Scan);
    assert!(info.stats_scope.complete);
    assert_eq!(extremes(&info), (Some("1.5"), Some("8192.5")));
}

#[test]
fn a_file_past_the_scan_cap_scans_the_float_column_on_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let path = float_parquet(dir.path(), DataType::Float64, &[ramp(4_096), ramp(4_097)]);
    let info = inspect(&path, None).unwrap();

    assert_eq!(info.stats_scope.source, StatsSource::Metadata);
    assert!(info.stats_scope.complete);
    assert_eq!(info.stats_scope.rows, 8_193);
    assert_eq!(extremes(&info), (Some("1.5"), Some("4097.5")));
    assert_eq!(info.columns[0].stats.null_count, Some(0));
    let gaps = info.stats_scope.gaps.expect("the scan is named");
    assert_eq!(gaps.scanned, vec![info.columns[0].name.clone()]);
    assert!(gaps.left_out.is_empty());
}

#[test]
fn a_footer_with_only_one_extreme_is_scanned() {
    for bounds in [(Some(1.5), None), (None, Some(3.0))] {
        let dir = tempfile::tempdir().unwrap();
        let path = bounded_parquet(
            dir.path(),
            DataType::Float64,
            &[vec![Some(1.5), Some(NAN), Some(3.0)]],
            bounds,
        );
        let info = inspect(&path, None).unwrap();

        assert_eq!(info.stats_scope.source, StatsSource::Scan, "{bounds:?}");
        assert_eq!(extremes(&info), (Some("1.5"), Some("3.0")), "{bounds:?}");
    }
}

#[test]
fn an_integer_column_with_no_footer_extremes_is_not_scanned() {
    let (info, _dir) = one_group(DataType::Int64, vec![Some(1.0), Some(2.0), Some(3.0)]);

    assert_eq!(info.stats_scope.source, StatsSource::Metadata);
    assert_eq!(extremes(&info), (None, None));
    assert_eq!(info.columns[0].stats.null_count, Some(0));
}
