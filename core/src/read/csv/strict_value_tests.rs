use arrow::array::{Array, ArrayRef, RecordBatch, StringArray};
use arrow::compute::kernels::cast_utils::Parser;
use arrow::datatypes::Float64Type;
use arrow::datatypes::{DataType, Field, Schema, SchemaRef};
use std::sync::Arc;

use crate::IqlebError;

use super::strict::{strict_date, strict_float, strict_int};
use super::strict_text::{strict_text, text_strict};
use super::test_support::no_padding;

#[test]
fn strict_int_keeps_the_forms_arrow_accepted_and_refuses_padded_codes() {
    for (raw, expected) in [
        ("0", Some(0)),
        ("-0", Some(0)),
        ("-5", Some(-5)),
        ("+7", None),
        (" 12 ", Some(12)),
        ("9223372036854775807", Some(i64::MAX)),
        ("-9223372036854775808", Some(i64::MIN)),
        ("02134", None),
        ("-007", None),
        ("+007", None),
        ("00", None),
        ("9223372036854775808", None),
        ("1.5", None),
        ("abc", None),
    ] {
        assert_eq!(strict_int(raw), expected, "{raw}");
    }
}

#[test]
fn strict_float_keeps_the_forms_arrow_accepted_and_refuses_padded_codes() {
    for (raw, expected) in [
        ("0", Some(0.0)),
        ("-0", Some(-0.0)),
        ("0.5", Some(0.5)),
        ("-0.25", Some(-0.25)),
        ("0e5", Some(0.0)),
        ("0E5", Some(0.0)),
        ("1.50", Some(1.5)),
        ("1e5", Some(100_000.0)),
        (".5", Some(0.5)),
        (" 1.5 ", Float64Type::parse(" 1.5 ")),
        ("inf", Some(f64::INFINITY)),
        ("-inf", Some(f64::NEG_INFINITY)),
        ("+inf", Some(f64::INFINITY)),
        ("Infinity", Some(f64::INFINITY)),
        ("-INFINITY", Some(f64::NEG_INFINITY)),
        ("+2.5", Some(2.5)),
        ("+.5", Some(0.5)),
        ("+1e3", Some(1000.0)),
        ("+5.", Some(5.0)),
        ("0101.21", None),
        ("+007", None),
        ("+00.5", None),
        ("+7", None),
        ("+15551234567", None),
        ("+", None),
        ("inf.", None),
        ("-Infinityx", None),
        ("0x1F", None),
        ("-0101.21", None),
        ("00.5", None),
        ("00", None),
        ("007e2", None),
        ("abc", None),
    ] {
        assert_eq!(strict_float(raw), expected, "{raw}");
    }
    assert!(strict_float("NaN").is_some_and(f64::is_nan));
}

#[test]
fn strict_float_refuses_values_whose_range_or_leading_zeros_change_them() {
    for (raw, expected) in [
        ("1e999", None),
        ("-1e999", None),
        ("1e-999", None),
        ("0.0001e-999", None),
        ("0e-999", Some(0.0)),
        ("0.000e5", Some(0.0)),
        ("0.5e1", Some(5.0)),
        ("-0.5", Some(-0.5)),
        ("-01.5", None),
        ("9007199254740993", None),
        ("9007199254740992", Some(9_007_199_254_740_992.0)),
    ] {
        assert_eq!(strict_float(raw), expected, "{raw}");
    }
}

#[test]
fn strict_date_accepts_only_real_iso_calendar_days_from_year_one() {
    for (raw, expected) in [
        ("1970-01-01", Some(0)),
        ("2024-01-02", Some(19_724)),
        ("2024-02-29", Some(19_782)),
        ("1969-12-31", Some(-1)),
        ("0001-01-01", Some(-719_162)),
        ("9999-12-31", Some(2_932_896)),
        ("0000-01-01", None),
        ("2023-02-29", None),
        ("1900-02-29", None),
        ("2024-04-31", None),
        ("2024-13-01", None),
        ("2024-00-10", None),
        ("2024-01-00", None),
        ("2024-01-32", None),
        ("2024-1-01", None),
        ("+024-01-01", None),
        (" 2024-01-01", None),
        ("2024-01-01 ", None),
        ("2024/01/01", None),
        ("2024-01-01T00:00", None),
        ("", None),
    ] {
        assert_eq!(strict_date(raw), expected, "{raw}");
    }
}

fn strict_batch(zips: &[Option<&str>], days: &[Option<&str>]) -> (SchemaRef, RecordBatch) {
    let schema: SchemaRef = Arc::new(Schema::new(vec![
        Field::new("zip", DataType::Int64, true),
        Field::new("day", DataType::Date32, true),
    ]));
    let text = |values: &[Option<&str>]| Arc::new(StringArray::from(values.to_vec())) as ArrayRef;
    let batch = RecordBatch::try_new(text_strict(&schema), vec![text(zips), text(days)]).unwrap();
    (schema, batch)
}

#[test]
fn strict_text_decodes_valid_integers_and_dates_with_nulls() {
    let (schema, batch) = strict_batch(
        &[Some("10"), None, Some("-5")],
        &[Some("2024-01-02"), Some("2024-01-03"), None],
    );
    let decoded = strict_text(batch, &schema, 2, &no_padding()).unwrap();
    assert_eq!(decoded.schema(), schema);
    let zips = decoded
        .column(0)
        .as_any()
        .downcast_ref::<arrow::array::Int64Array>()
        .unwrap();
    assert_eq!(zips.iter().collect::<Vec<_>>(), [Some(10), None, Some(-5)]);
    assert_eq!(decoded.column(1).null_count(), 1);
}

#[test]
fn strict_text_names_the_earliest_rejected_row_and_every_column_it_breaks() {
    let (schema, batch) = strict_batch(
        &[Some("10"), Some("02134"), Some("x")],
        &[Some("2024-01-02"), Some("2024-13-45"), Some("2024-01-02")],
    );
    let err = strict_text(batch, &schema, 5, &no_padding()).unwrap_err();
    match err {
        IqlebError::ValueOutOfRange {
            column,
            also,
            detail,
            ..
        } => {
            assert_eq!(column, "zip");
            assert_eq!(also, ["day"]);
            assert!(
                detail
                    .to_string()
                    .ends_with("Cannot parse '02134' as an integer at line 6"),
                "{detail}"
            );
        }
        other => panic!("{other}"),
    }
}
