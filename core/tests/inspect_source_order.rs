use crate::common;
use crate::common::ipc_file::ipc_file;
use crate::common::parquet_footer::parquet_bytes;

use apache_avro::types::Value;
use apache_avro::{Schema as AvroSchema, Writer};
use arrow::array::{
    ArrayRef, Decimal128Array, DurationMicrosecondArray, DurationMillisecondArray,
    DurationNanosecondArray, DurationSecondArray, RecordBatch,
};
use arrow::datatypes::{Field, Schema};
use common::inspect;
use iqleb_core::{ColumnStats, Inspection, StatsSource};
use parquet::file::properties::{EnabledStatistics, WriterProperties};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn decimals(column: &str, unscaled: Vec<i128>) -> RecordBatch {
    let array = Decimal128Array::from(unscaled)
        .with_precision_and_scale(10, 2)
        .unwrap();
    batch_of(column, Arc::new(array))
}

fn batch_of(column: &str, array: ArrayRef) -> RecordBatch {
    let schema = Schema::new(vec![Field::new(column, array.data_type().clone(), true)]);
    RecordBatch::try_new(Arc::new(schema), vec![array]).unwrap()
}

fn prices() -> RecordBatch {
    decimals("price", vec![500, 900, 1000, 2000])
}

fn amounts() -> RecordBatch {
    decimals("amount", vec![-500, -100, -300])
}

fn write_parquet(
    dir: &Path,
    name: &str,
    batch: &RecordBatch,
    row_group_rows: usize,
    statistics: EnabledStatistics,
) -> PathBuf {
    let path = dir.join(name);
    let properties = WriterProperties::builder()
        .set_max_row_group_row_count(Some(row_group_rows))
        .set_statistics_enabled(statistics)
        .build();
    std::fs::write(&path, parquet_bytes(batch, Some(properties))).unwrap();
    path
}

fn write_arrow(dir: &Path, name: &str, batch: &RecordBatch) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, ipc_file(batch)).unwrap();
    path
}

fn stats_of(info: &Inspection, column: &str) -> ColumnStats {
    info.columns
        .iter()
        .find(|c| c.name == column)
        .unwrap_or_else(|| panic!("no column {column}"))
        .stats
        .clone()
}

fn assert_range(path: &Path, column: &str, min: &str, max: &str) -> Inspection {
    let info = inspect(path);
    let stats = stats_of(&info, column);
    assert_eq!(
        (stats.min.as_deref(), stats.max.as_deref()),
        (Some(min), Some(max)),
        "{}",
        path.display()
    );
    info
}

#[test]
fn an_avro_decimal_reports_its_numeric_extremes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("prices.avro");
    let schema = AvroSchema::parse_str(
        r#"{"type":"record","name":"Row","fields":[
            {"name":"price","type":{"type":"bytes","logicalType":"decimal","precision":10,"scale":2}}
        ]}"#,
    )
    .unwrap();
    let mut writer = Writer::new(&schema, File::create(&path).unwrap()).unwrap();
    for unscaled in [
        vec![0x01, 0xF4],
        vec![0x03, 0x84],
        vec![0x03, 0xE8],
        vec![0x07, 0xD0],
    ] {
        let row = Value::Record(vec![(
            "price".to_string(),
            Value::Decimal(apache_avro::Decimal::from(unscaled)),
        )]);
        writer.append_value(row).unwrap();
    }
    writer.flush().unwrap();
    drop(writer);
    assert_range(&path, "price", "5.00", "20.00");
}

#[test]
fn a_parquet_decimal_in_one_row_group_reports_its_numeric_extremes() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_parquet(
        dir.path(),
        "one_group.parquet",
        &prices(),
        4,
        EnabledStatistics::Page,
    );
    let info = assert_range(&path, "price", "5.00", "20.00");
    assert_eq!(info.stats_scope.source, StatsSource::Metadata);
}

#[test]
fn a_parquet_decimal_in_two_row_groups_reports_its_numeric_extremes() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_parquet(
        dir.path(),
        "two_groups.parquet",
        &prices(),
        2,
        EnabledStatistics::Page,
    );
    let info = assert_range(&path, "price", "5.00", "20.00");
    assert_eq!(info.stats_scope.source, StatsSource::Metadata);
}

#[test]
fn a_parquet_decimal_without_statistics_reports_its_numeric_extremes() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_parquet(
        dir.path(),
        "no_stats.parquet",
        &prices(),
        4,
        EnabledStatistics::None,
    );
    let info = assert_range(&path, "price", "5.00", "20.00");
    assert_eq!(info.stats_scope.source, StatsSource::Scan);
}

#[test]
fn negative_parquet_decimals_in_two_row_groups_report_their_numeric_extremes() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_parquet(
        dir.path(),
        "amounts.parquet",
        &amounts(),
        2,
        EnabledStatistics::Page,
    );
    assert_range(&path, "amount", "-5.00", "-1.00");
}

#[test]
fn an_arrow_decimal_reports_its_numeric_extremes() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_arrow(dir.path(), "prices.arrow", &prices());
    assert_range(&path, "price", "5.00", "20.00");
}

#[test]
fn negative_arrow_decimals_report_their_numeric_extremes() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_arrow(dir.path(), "amounts.arrow", &amounts());
    assert_range(&path, "amount", "-5.00", "-1.00");
}

#[test]
fn arrow_durations_report_the_shortest_and_longest() {
    let dir = tempfile::tempdir().unwrap();
    let seconds = batch_of(
        "took",
        Arc::new(DurationSecondArray::from(vec![1, 2, 10, 90])),
    );
    let path = write_arrow(dir.path(), "durations.arrow", &seconds);
    assert_range(&path, "took", "PT1S", "PT1M30S");
}

#[test]
fn arrow_durations_of_every_unit_report_the_shortest_and_longest() {
    let dir = tempfile::tempdir().unwrap();
    let millis = batch_of(
        "took",
        Arc::new(DurationMillisecondArray::from(vec![1_500, 250, 10_000])),
    );
    assert_range(
        &write_arrow(dir.path(), "millis.arrow", &millis),
        "took",
        "PT0.25S",
        "PT10S",
    );
    let micros = batch_of(
        "took",
        Arc::new(DurationMicrosecondArray::from(vec![-3, 20, -100])),
    );
    assert_range(
        &write_arrow(dir.path(), "micros.arrow", &micros),
        "took",
        "-PT0.0001S",
        "PT0.00002S",
    );
    let nanos = batch_of(
        "took",
        Arc::new(DurationNanosecondArray::from(vec![
            1_000_000_000,
            999_999_999,
            3_600_000_000_000,
        ])),
    );
    assert_range(
        &write_arrow(dir.path(), "nanos.arrow", &nanos),
        "took",
        "PT0.999999999S",
        "PT1H",
    );
}
