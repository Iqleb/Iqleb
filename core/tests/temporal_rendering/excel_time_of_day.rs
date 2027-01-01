use super::support::*;
use arrow::array::{Date32Array, TimestampMicrosecondArray};
use iqleb_core::OutputFormat;
use std::sync::Arc;

fn message_for(kind: Binary, value: Arc<dyn arrow::array::Array>, column: &str) -> String {
    let (error, path) = refusal_from(kind, &[one_column_batch(column, value)], OutputFormat::Xlsx);
    assert_eq!(error.kind(), "excel-date-out-of-range", "{error}");
    error.to_string().replace(&path, "INPUT")
}

fn time_value() -> Arc<TimestampMicrosecondArray> {
    Arc::new(TimestampMicrosecondArray::from(vec![Some(
        -2_209_075_200_000_000 + 36_610_000_000,
    )]))
}

#[test]
fn a_time_of_day_is_named_as_one_and_advice_omits_the_input_format() {
    assert_eq!(
        message_for(Binary::Parquet, time_value(), "t"),
        "Excel format supports dates from 1900-01-01 through 9999-12-31, not a time of day alone; column 't' of 'INPUT' contains 1899-12-31T10:10:10, a time of day. Convert to CSV or JSONL instead."
    );
    assert_eq!(
        message_for(Binary::Arrow, time_value(), "t"),
        "Excel format supports dates from 1900-01-01 through 9999-12-31, not a time of day alone; column 't' of 'INPUT' contains 1899-12-31T10:10:10, a time of day. Convert to CSV, JSONL, or Parquet instead."
    );
}

#[test]
fn a_date_before_1900_keeps_its_wording_and_omits_the_input_format() {
    let date = Arc::new(Date32Array::from(vec![Some(-25_568)]));
    assert_eq!(
        message_for(Binary::Parquet, date, "d"),
        "Excel format supports dates from 1900-01-01 through 9999-12-31; column 'd' of 'INPUT' contains 1899-12-31. Convert to CSV or JSONL instead."
    );
    let far = Arc::new(Date32Array::from(vec![Some(3_000_000)]));
    assert_eq!(
        message_for(Binary::Parquet, far, "d"),
        "Excel format supports dates from 1900-01-01 through 9999-12-31; column 'd' of 'INPUT' contains 10183-09-21. Convert to Arrow IPC instead."
    );
}

#[test]
fn advice_leaves_out_the_input_format_named_by_its_extension() {
    let advice = |path: &str, value: &str| {
        iqleb_core::IqlebError::ExcelDateOutOfRange {
            path: path.into(),
            column: "d".into(),
            value: value.into(),
        }
        .to_string()
        .rsplit("Convert to ")
        .next()
        .unwrap()
        .to_string()
    };
    for (path, expected) in [
        ("a.csv", "JSONL or Parquet instead."),
        ("a.CSV", "JSONL or Parquet instead."),
        ("a.jsonl", "CSV or Parquet instead."),
        ("a.parquet", "CSV or JSONL instead."),
        ("a.arrow", "CSV, JSONL, or Parquet instead."),
        ("a.feather", "CSV, JSONL, or Parquet instead."),
        ("a.ods", "CSV, JSONL, or Parquet instead."),
    ] {
        assert_eq!(advice(path, "1850-01-01"), expected, "{path}");
    }
    assert_eq!(advice("a.parquet", "0000-12-31"), "Arrow IPC instead.");
    assert_eq!(advice("a.arrow", "10000-01-01"), "Parquet instead.");
    assert_eq!(advice("a.feather", "10000-01-01"), "Parquet instead.");
    assert_eq!(
        advice("a.csv", "10000-01-01"),
        "Parquet or Arrow IPC instead."
    );
}
