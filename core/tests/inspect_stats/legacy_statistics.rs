use super::support::*;
use crate::common::parquet_footer::{parquet_bytes, rewrite_statistics};
use arrow::array::Array;
use iqleb_core::StatsSource;
use std::path::{Path, PathBuf};

pub(super) fn legacy_only_footer(path: &Path, stats: Vec<parquet::file::statistics::Statistics>) {
    legacy_footer_in(path, None, stats);
}

pub(super) fn legacy_footer_in(
    path: &Path,
    only_group: Option<usize>,
    stats: Vec<parquet::file::statistics::Statistics>,
) {
    rewrite_statistics(path, |group, column| {
        only_group
            .is_none_or(|only| only == group)
            .then(|| stats[column].clone())
    });
}

fn legacy_parquet(dir: &Path, rows: &[(u32, i32, &str)]) -> PathBuf {
    use arrow::array::{Array, Int32Array, StringArray, UInt32Array};
    use parquet::file::statistics::Statistics;
    let unsigned: UInt32Array = rows.iter().map(|r| r.0).collect();
    let signed: Int32Array = rows.iter().map(|r| r.1).collect();
    let text: StringArray = rows.iter().map(|r| Some(r.2)).collect();
    let schema = std::sync::Arc::new(arrow::datatypes::Schema::new(vec![
        arrow::datatypes::Field::new("u32", unsigned.data_type().clone(), false),
        arrow::datatypes::Field::new("i32", signed.data_type().clone(), false),
        arrow::datatypes::Field::new("s", text.data_type().clone(), false),
    ]));
    let batch = arrow::record_batch::RecordBatch::try_new(
        schema,
        vec![
            std::sync::Arc::new(unsigned),
            std::sync::Arc::new(signed),
            std::sync::Arc::new(text),
        ],
    )
    .unwrap();
    let path = dir.join("legacy.parquet");
    std::fs::write(&path, parquet_bytes(&batch, None)).unwrap();
    let signed_order =
        |values: Vec<i32>| (*values.iter().min().unwrap(), *values.iter().max().unwrap());
    let (u_min, u_max) = signed_order(rows.iter().map(|r| r.0 as i32).collect());
    let (i_min, i_max) = signed_order(rows.iter().map(|r| r.1).collect());
    let s_min = rows.iter().map(|r| r.2.as_bytes()).min().unwrap();
    let s_max = rows.iter().map(|r| r.2.as_bytes()).max().unwrap();
    let signed_bytes = |a: &[u8], b: &[u8]| {
        let key = |v: &[u8]| v.iter().map(|b| *b as i8).collect::<Vec<_>>();
        if key(a) <= key(b) {
            (a.to_vec(), b.to_vec())
        } else {
            (b.to_vec(), a.to_vec())
        }
    };
    let (s_lo, s_hi) = signed_bytes(s_min, s_max);
    legacy_only_footer(
        &path,
        vec![
            Statistics::int32(Some(u_min), Some(u_max), None, Some(0), true),
            Statistics::int32(Some(i_min), Some(i_max), None, Some(0), true),
            Statistics::byte_array(Some(s_lo.into()), Some(s_hi.into()), None, Some(0), true),
        ],
    );
    path
}

#[test]
fn legacy_unsigned_and_string_statistics_are_scanned_not_trusted() {
    let dir = tempfile::tempdir().unwrap();
    let path = legacy_parquet(
        dir.path(),
        &[(1, -3, "a"), (2_147_483_653, 4, "é"), (7, 9, "z")],
    );
    let info = inspect_ok(&path);

    assert_eq!(info.stats_scope.source, StatsSource::Scan);
    let u32 = &column(&info, "u32").stats;
    assert_eq!(
        (u32.min.as_deref(), u32.max.as_deref()),
        (Some("1"), Some("2147483653"))
    );
    let s = &column(&info, "s").stats;
    assert_eq!((s.min.as_deref(), s.max.as_deref()), (Some("a"), Some("é")));
}

#[test]
fn a_large_legacy_file_keeps_its_footer_and_scans_the_string_and_the_unordered_integer() {
    let dir = tempfile::tempdir().unwrap();
    let rows: Vec<(u32, i32, &str)> = (0..9_000u32)
        .map(|i| {
            (
                i + 2_147_483_648,
                i as i32 - 5,
                if i == 0 { "é" } else { "a" },
            )
        })
        .collect();
    let info = inspect_ok(&legacy_parquet(dir.path(), &rows));

    assert_eq!(info.stats_scope.source, StatsSource::Metadata);
    assert_eq!(info.stats_scope.rows, 9_000);
    let u32 = &column(&info, "u32").stats;
    assert_eq!(
        (u32.null_count, u32.min.as_deref(), u32.max.as_deref()),
        (Some(0), Some("2147483648"), Some("2147492647"))
    );
    let s = &column(&info, "s").stats;
    assert_eq!(
        (s.null_count, s.min.as_deref(), s.max.as_deref()),
        (Some(0), Some("a"), Some("é"))
    );
    let gaps = info.stats_scope.gaps.as_ref().unwrap();
    assert_eq!(gaps.scanned, vec!["u32".to_owned(), "s".to_owned()]);
    assert!(gaps.left_out.is_empty());
    let signed = &column(&info, "i32").stats;
    assert_eq!(
        (signed.min.as_deref(), signed.max.as_deref()),
        (Some("-5"), Some("8994"))
    );
}

#[test]
fn a_legacy_signed_column_keeps_the_deprecated_statistics_when_it_is_the_only_column() {
    use arrow::array::Int32Array;
    use parquet::file::statistics::Statistics;
    let dir = tempfile::tempdir().unwrap();
    let path = float_parquet(
        dir.path(),
        std::sync::Arc::new(Int32Array::from(vec![-3, 4, 9])),
    );
    legacy_only_footer(
        &path,
        vec![Statistics::int32(Some(-3), Some(9), None, Some(0), true)],
    );
    let info = inspect_ok(&path);

    assert_eq!(info.stats_scope.source, StatsSource::Metadata);
    let v = &column(&info, "v").stats;
    assert_eq!(
        (v.min.as_deref(), v.max.as_deref()),
        (Some("-3"), Some("9"))
    );
}

fn grouped_u32_parquet(dir: &Path, groups: usize, rows_per_group: usize) -> PathBuf {
    use arrow::array::UInt32Array;
    let values: UInt32Array = (0..groups * rows_per_group)
        .map(|i| {
            if i < rows_per_group {
                [5u32, 2_147_483_653][i % 2]
            } else {
                6 + i as u32
            }
        })
        .collect();
    let schema = std::sync::Arc::new(arrow::datatypes::Schema::new(vec![
        arrow::datatypes::Field::new("v", arrow::datatypes::DataType::UInt32, false),
    ]));
    let batch =
        arrow::record_batch::RecordBatch::try_new(schema, vec![std::sync::Arc::new(values)])
            .unwrap();
    let path = dir.join("one_legacy_group.parquet");
    let properties = parquet::file::properties::WriterProperties::builder()
        .set_max_row_group_row_count(Some(rows_per_group))
        .build();
    std::fs::write(&path, parquet_bytes(&batch, Some(properties))).unwrap();
    legacy_footer_in(
        &path,
        Some(0),
        vec![parquet::file::statistics::Statistics::int32(
            Some(2_147_483_653_u32 as i32),
            Some(5),
            None,
            Some(0),
            true,
        )],
    );
    path
}

#[test]
fn one_legacy_row_group_among_current_ones_is_scanned_for_the_column_in_a_large_file() {
    let dir = tempfile::tempdir().unwrap();
    let info = inspect_ok(&grouped_u32_parquet(dir.path(), 3, 4_000));

    assert_eq!(info.stats_scope.source, StatsSource::Metadata);
    let v = &column(&info, "v").stats;
    assert_eq!(
        (v.null_count, v.min.as_deref(), v.max.as_deref()),
        (Some(0), Some("5"), Some("2147483653"))
    );
}

#[test]
fn one_legacy_row_group_among_current_ones_is_scanned_in_a_small_file() {
    let dir = tempfile::tempdir().unwrap();
    let info = inspect_ok(&grouped_u32_parquet(dir.path(), 3, 1_000));

    assert_eq!(info.stats_scope.source, StatsSource::Scan);
    let v = &column(&info, "v").stats;
    assert_eq!(
        (v.min.as_deref(), v.max.as_deref()),
        (Some("5"), Some("2147483653"))
    );
}

#[test]
fn a_legacy_boolean_column_keeps_its_footer_statistics_in_a_large_file() {
    use arrow::array::{BooleanArray, Int32Array};
    use parquet::file::statistics::Statistics;
    let dir = tempfile::tempdir().unwrap();
    let rows = 9_000;
    let flags: BooleanArray = (0..rows).map(|i| Some(i % 2 == 0)).collect();
    let numbers: Int32Array = (0..rows).collect();
    let schema = std::sync::Arc::new(arrow::datatypes::Schema::new(vec![
        arrow::datatypes::Field::new("flag", arrow::datatypes::DataType::Boolean, false),
        arrow::datatypes::Field::new("n", arrow::datatypes::DataType::Int32, false),
    ]));
    let batch = arrow::record_batch::RecordBatch::try_new(
        schema,
        vec![std::sync::Arc::new(flags), std::sync::Arc::new(numbers)],
    )
    .unwrap();
    let path = dir.path().join("flags.parquet");
    std::fs::write(&path, parquet_bytes(&batch, None)).unwrap();
    legacy_only_footer(
        &path,
        vec![
            Statistics::boolean(Some(false), Some(true), None, Some(0), true),
            Statistics::int32(Some(0), Some(8_999), None, Some(0), true),
        ],
    );
    let info = inspect_ok(&path);

    assert_eq!(info.stats_scope.source, StatsSource::Metadata);
    let flag = &column(&info, "flag").stats;
    assert_eq!(
        (flag.min.as_deref(), flag.max.as_deref()),
        (Some("false"), Some("true"))
    );
    let n = &column(&info, "n").stats;
    assert_eq!(
        (n.min.as_deref(), n.max.as_deref()),
        (Some("0"), Some("8999"))
    );
}

fn parquet_of(
    dir: &Path,
    columns: Vec<(&str, arrow::array::ArrayRef)>,
    group_rows: usize,
) -> PathBuf {
    let batch = arrow::record_batch::RecordBatch::try_from_iter_with_nullable(
        columns.into_iter().map(|(name, array)| (name, array, true)),
    )
    .unwrap();
    let path = dir.join("columns.parquet");
    let properties = parquet::file::properties::WriterProperties::builder()
        .set_max_row_group_row_count(Some(group_rows))
        .build();
    std::fs::write(&path, parquet_bytes(&batch, Some(properties))).unwrap();
    path
}

fn doubles(rows: usize) -> arrow::array::ArrayRef {
    std::sync::Arc::new(
        (0..rows)
            .map(|i| Some(i as f64 + 2.5))
            .collect::<arrow::array::Float64Array>(),
    )
}

fn min_max(info: &iqleb_core::Inspection, name: &str) -> (Option<String>, Option<String>) {
    let stats = &column(info, name).stats;
    (stats.min.clone(), stats.max.clone())
}

#[test]
fn a_struct_only_file_is_scanned_for_its_null_count() {
    use arrow::array::{ArrayRef, Int32Array, StructArray};
    use arrow::datatypes::{DataType, Field};
    let dir = tempfile::tempdir().unwrap();
    let field = std::sync::Arc::new(Field::new("x", DataType::Int32, true));
    let values: ArrayRef = std::sync::Arc::new(Int32Array::from(vec![1, 2]));
    let nulls = arrow::buffer::NullBuffer::from(vec![true, false]);
    let column_of = StructArray::new(vec![field].into(), vec![values], Some(nulls));
    let path = parquet_of(
        dir.path(),
        vec![("s", std::sync::Arc::new(column_of))],
        1_000,
    );
    let info = inspect_ok(&path);

    assert_eq!(column(&info, "s").stats.null_count, Some(1));
}

#[test]
fn a_large_legacy_file_leaves_out_an_unordered_binary_column_but_not_a_nested_one() {
    use arrow::array::{ArrayRef, BinaryArray, ListArray};
    use arrow::datatypes::UInt32Type;
    use parquet::file::statistics::Statistics;
    let dir = tempfile::tempdir().unwrap();
    let rows = 9_000usize;
    let binary: ArrayRef = std::sync::Arc::new(BinaryArray::from_iter_values(
        (0..rows).map(|_| b"ab".as_slice()),
    ));
    let list: ArrayRef = std::sync::Arc::new(ListArray::from_iter_primitive::<UInt32Type, _, _>(
        (0..rows).map(|_| Some([Some(1u32)])),
    ));
    let path = parquet_of(dir.path(), vec![("b", binary), ("l", list)], rows);
    legacy_only_footer(
        &path,
        vec![
            Statistics::byte_array(
                Some(b"ab".to_vec().into()),
                Some(b"ab".to_vec().into()),
                None,
                Some(0),
                true,
            ),
            Statistics::int32(Some(1), Some(1), None, Some(0), true),
        ],
    );
    let info = inspect_ok(&path);

    let gaps = info.stats_scope.gaps.as_ref().unwrap();
    assert!(gaps.scanned.is_empty());
    assert_eq!(
        gaps.left_out
            .iter()
            .map(|left| (left.column.as_str(), format!("{:?}", left.reason)))
            .collect::<Vec<_>>(),
        vec![("b", "FooterInexact".to_owned())]
    );
}

#[test]
fn a_statistic_without_a_null_count_is_not_read_as_zero_nulls() {
    use arrow::array::Int32Array;
    use parquet::file::statistics::Statistics;
    let dir = tempfile::tempdir().unwrap();
    let values = std::sync::Arc::new(Int32Array::from(vec![Some(1), None, Some(3)]));
    let path = parquet_of(dir.path(), vec![("v", values)], 1_000);
    legacy_only_footer(
        &path,
        vec![Statistics::int32(Some(1), Some(3), None, None, false)],
    );
    let info = inspect_ok(&path);

    assert_eq!(column(&info, "v").stats.null_count, Some(1));
}

#[test]
fn a_row_group_without_a_minimum_leaves_the_file_without_one() {
    use arrow::array::Int32Array;
    use parquet::file::statistics::Statistics;
    let dir = tempfile::tempdir().unwrap();
    let values = std::sync::Arc::new(Int32Array::from_iter_values(0..10_000));
    let path = parquet_of(dir.path(), vec![("v", values)], 5_000);
    legacy_footer_in(
        &path,
        Some(0),
        vec![Statistics::int32(None, None, None, Some(0), false)],
    );
    let info = inspect_ok(&path);

    assert_eq!(info.stats_scope.source, StatsSource::Metadata);
    assert_eq!(min_max(&info, "v"), (None, None));
}

fn double_without_a_maximum(dir: &Path, rows: usize) -> PathBuf {
    let path = parquet_of(dir, vec![("v", doubles(rows))], rows);
    legacy_only_footer(
        &path,
        vec![parquet::file::statistics::Statistics::double(
            Some(2.5),
            None,
            None,
            Some(0),
            false,
        )],
    );
    path
}

#[test]
fn a_small_file_missing_one_float_bound_is_scanned_whole() {
    let dir = tempfile::tempdir().unwrap();
    let info = inspect_ok(&double_without_a_maximum(dir.path(), 3));

    assert_eq!(info.stats_scope.source, StatsSource::Scan);
    assert_eq!(min_max(&info, "v").1.as_deref(), Some("4.5"));
}

#[test]
fn a_large_file_missing_one_float_bound_scans_that_column() {
    let dir = tempfile::tempdir().unwrap();
    let info = inspect_ok(&double_without_a_maximum(dir.path(), 9_000));

    assert_eq!(info.stats_scope.source, StatsSource::Metadata);
    let gaps = info.stats_scope.gaps.as_ref().unwrap();
    assert_eq!(gaps.scanned, vec!["v".to_owned()]);
    assert_eq!(min_max(&info, "v").1.as_deref(), Some("9001.5"));
}

#[test]
fn an_all_null_float_column_of_a_large_file_is_not_scanned() {
    use arrow::array::{Float64Array, Int32Array};
    let dir = tempfile::tempdir().unwrap();
    let empty = std::sync::Arc::new(Float64Array::from(vec![None; 9_000]));
    let ids = std::sync::Arc::new(Int32Array::from_iter_values(0..9_000));
    let info = inspect_ok(&parquet_of(
        dir.path(),
        vec![("v", empty), ("n", ids)],
        9_000,
    ));

    assert_eq!(info.stats_scope.source, StatsSource::Metadata);
    assert!(info.stats_scope.gaps.is_none());
}

#[test]
fn one_inexact_string_bound_in_a_small_file_is_enough_to_scan_it() {
    use arrow::array::StringArray;
    use parquet::file::statistics::{Statistics, ValueStatistics};
    let dir = tempfile::tempdir().unwrap();
    let values = std::sync::Arc::new(StringArray::from(vec!["a", "b"]));
    let path = parquet_of(dir.path(), vec![("s", values)], 1_000);
    legacy_only_footer(
        &path,
        vec![Statistics::ByteArray(
            ValueStatistics::new(
                Some(b"a".to_vec().into()),
                Some(b"c".to_vec().into()),
                None,
                Some(0),
                false,
            )
            .with_max_is_exact(false),
        )],
    );
    let info = inspect_ok(&path);

    assert_eq!(info.stats_scope.source, StatsSource::Scan);
    assert_eq!(min_max(&info, "s").1.as_deref(), Some("b"));
}

#[test]
fn a_footer_float_minimum_of_negative_zero_reads_as_zero_and_other_minima_are_kept() {
    for (low, shown) in [(0.0_f64, "0.0"), (2.5, "2.5")] {
        let dir = tempfile::tempdir().unwrap();
        let values = std::sync::Arc::new(arrow::array::Float64Array::from(vec![low, 3.5]));
        let info = inspect_ok(&parquet_of(dir.path(), vec![("v", values)], 1_000));

        assert_eq!(info.stats_scope.source, StatsSource::Metadata);
        assert_eq!(min_max(&info, "v").0.as_deref(), Some(shown));
    }
}

#[test]
fn footer_times_past_midnight_are_marked_rather_than_dropped() {
    use arrow::array::{Time32MillisecondArray, Time64MicrosecondArray};
    let dir = tempfile::tempdir().unwrap();
    let short = std::sync::Arc::new(Time32MillisecondArray::from(vec![90_000_000]));
    let long = std::sync::Arc::new(Time64MicrosecondArray::from(vec![90_000_000_000]));
    let info = inspect_ok(&parquet_of(
        dir.path(),
        vec![("short", short), ("long", long)],
        1_000,
    ));

    assert_eq!(info.stats_scope.source, StatsSource::Metadata);
    for name in ["short", "long"] {
        let max = min_max(&info, name).1.unwrap_or_default();
        assert!(max.starts_with("90000000"), "{name}: {max}");
    }
}

const BUDGET_CHILD: &str = "IQLEB_PARQUET_STATS_BUDGET_CHILD";

#[test]
fn a_fixed_width_column_exactly_at_the_memory_budget_keeps_its_footer_statistics() {
    if std::env::var_os(BUDGET_CHILD).is_some() {
        let dir = tempfile::tempdir().unwrap();
        let wide = arrow::array::FixedSizeBinaryArray::try_from_iter(std::iter::once([7u8; 8_192]))
            .unwrap();
        let path = parquet_of(dir.path(), vec![("w", std::sync::Arc::new(wide))], 1_000);
        assert_eq!(inspect_ok(&path).stats_scope.source, StatsSource::Metadata);
        return;
    }
    let test = concat!(
        module_path!(),
        "::a_fixed_width_column_exactly_at_the_memory_budget_keeps_its_footer_statistics"
    );
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test.split_once("::").unwrap().1, "--nocapture"])
        .env(BUDGET_CHILD, "1")
        .env("IQLEB_MEMORY_BUDGET_MB", "64")
        .output()
        .unwrap();
    assert!(
        crate::common::passed_one_test(&output),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
}

#[test]
fn a_nested_column_holding_a_value_wider_than_the_budget_allows_is_not_reported_left_out() {
    if std::env::var_os(BUDGET_CHILD).is_some() {
        use arrow::array::{ArrayRef, FixedSizeBinaryArray, Int32Array, StructArray};
        let dir = tempfile::tempdir().unwrap();
        let wide: ArrayRef = std::sync::Arc::new(
            FixedSizeBinaryArray::try_from_iter(std::iter::once([7u8; 8_193])).unwrap(),
        );
        let field = std::sync::Arc::new(arrow::datatypes::Field::new(
            "w",
            wide.data_type().clone(),
            true,
        ));
        let nested = StructArray::from(vec![(field, wide)]);
        let ids = std::sync::Arc::new(Int32Array::from(vec![1]));
        let path = parquet_of(
            dir.path(),
            vec![("s", std::sync::Arc::new(nested)), ("n", ids)],
            1_000,
        );
        let info = inspect_ok(&path);
        assert_eq!(info.stats_scope.source, StatsSource::Metadata);
        assert!(
            info.stats_scope.gaps.is_none(),
            "{:?}",
            info.stats_scope.gaps
        );
        return;
    }
    let test = concat!(
        module_path!(),
        "::a_nested_column_holding_a_value_wider_than_the_budget_allows_is_not_reported_left_out"
    );
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test.split_once("::").unwrap().1, "--nocapture"])
        .env(BUDGET_CHILD, "1")
        .env("IQLEB_MEMORY_BUDGET_MB", "64")
        .output()
        .unwrap();
    assert!(
        crate::common::passed_one_test(&output),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
}

fn min_max_of(path: &Path) -> (Option<String>, Option<String>) {
    let info = inspect_ok(path);
    let stats = &column(&info, "v").stats;
    (stats.min.clone(), stats.max.clone())
}

fn pair(min: &str, max: &str) -> (Option<String>, Option<String>) {
    (Some(min.to_owned()), Some(max.to_owned()))
}

const PAST_ONE_BATCH: usize = 9_000;

fn scanned_column(info: &iqleb_core::Inspection) -> Vec<String> {
    info.stats_scope
        .gaps
        .as_ref()
        .map_or_else(Vec::new, |gaps| gaps.scanned.clone())
}

#[test]
fn an_unsigned_64_bit_column_with_legacy_statistics_is_scanned_in_a_large_file() {
    use arrow::array::UInt64Array;
    use parquet::file::statistics::Statistics;
    let dir = tempfile::tempdir().unwrap();
    let values = (1..PAST_ONE_BATCH as u64).chain([u64::MAX]);
    let path = float_parquet(
        dir.path(),
        std::sync::Arc::new(UInt64Array::from_iter_values(values)),
    );
    legacy_only_footer(
        &path,
        vec![Statistics::int64(
            Some(-1),
            Some(8_999),
            None,
            Some(0),
            true,
        )],
    );

    assert_eq!(min_max_of(&path), pair("1", "18446744073709551615"));
    assert_eq!(scanned_column(&inspect_ok(&path)), ["v"]);
}

#[test]
fn large_float_columns_without_footer_extremes_are_scanned_at_every_width() {
    use arrow::array::{Array, Float32Array, Float64Array};
    use arrow::datatypes::DataType;
    use parquet::file::statistics::Statistics;
    let values = || (0..PAST_ONE_BATCH).map(|row| row as f32 - 1.0);
    let singles = Float32Array::from_iter_values(values());
    let halves = arrow::compute::cast(&singles, &DataType::Float16).unwrap();
    let doubles = Float64Array::from_iter_values(values().map(f64::from));
    let columns: [(std::sync::Arc<dyn Array>, Statistics, &str); 3] = [
        (
            std::sync::Arc::new(singles),
            Statistics::float(None, None, None, Some(0), false),
            "8998.0",
        ),
        (
            halves,
            Statistics::fixed_len_byte_array(None, None, None, Some(0), false),
            "9000.0",
        ),
        (
            std::sync::Arc::new(doubles),
            Statistics::double(None, None, None, Some(0), false),
            "8998.0",
        ),
    ];
    for (array, statistics, max) in columns {
        let width = array.data_type().clone();
        let dir = tempfile::tempdir().unwrap();
        let path = float_parquet(dir.path(), array);
        legacy_only_footer(&path, vec![statistics]);

        assert_eq!(min_max_of(&path), pair("-1.0", max), "{width}");
        assert_eq!(scanned_column(&inspect_ok(&path)), ["v"], "{width}");
    }
}

#[test]
fn a_negative_zero_minimum_is_reported_as_zero() {
    use arrow::array::Float64Array;
    let dir = tempfile::tempdir().unwrap();
    let values = (0..PAST_ONE_BATCH).map(|row| if row == 0 { -0.0 } else { row as f64 });
    let path = float_parquet(
        dir.path(),
        std::sync::Arc::new(Float64Array::from_iter_values(values)),
    );

    assert_eq!(min_max_of(&path), pair("0.0", "8999.0"));
}

fn declare_uncompressed_sizes(path: &Path, sizes: [i64; 3]) {
    use crate::common::parquet_footer::{refooted, Thrift};
    let bytes = refooted(&std::fs::read(path).unwrap(), |footer| {
        let Thrift::List(_, groups) = footer.field(4) else {
            panic!("row groups are not a list");
        };
        for (group, size) in groups.iter_mut().zip(sizes) {
            let Thrift::List(_, columns) = group.field(1) else {
                panic!("columns are not a list");
            };
            columns[0].field(3).set(6, Thrift::I64(size));
        }
    });
    std::fs::write(path, bytes).unwrap();
}

#[test]
fn declared_column_sizes_that_overflow_together_leave_the_column_unscanned() {
    let dir = tempfile::tempdir().unwrap();
    let path = grouped_u32_parquet(dir.path(), 3, 4_000);
    declare_uncompressed_sizes(&path, [i64::MAX, i64::MAX, 2]);
    let info = inspect_ok(&path);

    let gaps = info.stats_scope.gaps.as_ref().unwrap();
    assert!(gaps.scanned.is_empty(), "{:?}", gaps.scanned);
    assert_eq!(column(&info, "v").stats.max, None);
}

#[test]
fn a_negative_declared_column_size_does_not_stop_the_scan() {
    let dir = tempfile::tempdir().unwrap();
    let path = grouped_u32_parquet(dir.path(), 3, 4_000);
    declare_uncompressed_sizes(&path, [-1, -1, -1]);
    let info = inspect_ok(&path);

    let gaps = info.stats_scope.gaps.as_ref().unwrap();
    assert_eq!(gaps.scanned, vec!["v".to_owned()]);
    assert_eq!(column(&info, "v").stats.max.as_deref(), Some("2147483653"));
}
