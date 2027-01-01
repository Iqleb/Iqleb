use iqleb_core::OutputFormat;
use serde_json::Value;

use crate::generators::EXCEL_EXACT_INT;
use crate::harness::one_column;
use crate::model::{Cell, ColType, Leaf};
use chrono::NaiveDateTime;

#[test]
pub(crate) fn xlsx_cannot_tell_an_empty_string_from_a_null() {
    assert_eq!(
        one_column(
            ColType::Scalar(Leaf::Str),
            vec![
                Cell::Str(String::new()),
                Cell::Str("  ".to_string()),
                Cell::Str("\t".to_string()),
                Cell::Null,
                Cell::Str("kept".to_string()),
            ],
            OutputFormat::Xlsx,
        ),
        vec![
            Value::Null,
            Value::String("  ".to_string()),
            Value::String("\t".to_string()),
            Value::Null,
            Value::String("kept".to_string())
        ]
    );
}

fn ts(literal: &str) -> Cell {
    Cell::Timestamp(
        NaiveDateTime::parse_from_str(literal, "%Y-%m-%dT%H:%M:%S%.f")
            .expect("a literal timestamp")
            .and_utc()
            .timestamp_micros(),
    )
}

#[test]
pub(crate) fn xlsx_resolves_a_timestamp_to_the_serials_own_precision() {
    let cells = vec![
        ts("2024-01-15T10:30:00.123456"),
        ts("2024-01-15T10:30:00.000500"),
        ts("2024-01-15T10:30:00.001"),
    ];
    assert_eq!(
        one_column(
            ColType::Scalar(Leaf::Timestamp),
            cells.clone(),
            OutputFormat::Xlsx
        ),
        vec![
            Value::String("2024-01-15T10:30:00.123456".to_string()),
            Value::String("2024-01-15T10:30:00.000500".to_string()),
            Value::String("2024-01-15T10:30:00.001".to_string()),
        ]
    );
    assert_eq!(
        one_column(ColType::Scalar(Leaf::Timestamp), cells, OutputFormat::Csv)[0],
        Value::String("2024-01-15T10:30:00.123456".to_string())
    );
}

#[test]
pub(crate) fn xlsx_reads_a_column_of_sixteen_digit_milliseconds_to_the_millisecond() {
    let read = |cells| one_column(ColType::Scalar(Leaf::Timestamp), cells, OutputFormat::Xlsx);
    assert_eq!(
        read(vec![ts("9999-12-31T23:59:59")]),
        vec![Value::String("9999-12-31T23:59:59".to_string())]
    );
    assert_eq!(
        read(vec![ts("2024-03-15T00:59:59.999999")]),
        vec![Value::String("2024-03-15T01:00:00".to_string())]
    );
    assert_eq!(
        read(vec![
            ts("2024-03-15T00:59:59.999999"),
            ts("2024-01-15T10:30:00.123456"),
        ]),
        vec![
            Value::String("2024-03-15T00:59:59.999999".to_string()),
            Value::String("2024-01-15T10:30:00.123456".to_string()),
        ]
    );
}

#[test]
pub(crate) fn xlsx_keeps_integers_past_fifteen_digits_as_text() {
    let cells = vec![
        Cell::Int(EXCEL_EXACT_INT),
        Cell::Int(EXCEL_EXACT_INT + 1),
        Cell::Int(i64::MAX),
    ];
    assert_eq!(
        one_column(
            ColType::Scalar(Leaf::Int),
            cells.clone(),
            OutputFormat::Xlsx
        ),
        vec![
            serde_json::json!("9007199254740992"),
            serde_json::json!("9007199254740993"),
            serde_json::json!("9223372036854775807"),
        ]
    );
    assert_eq!(
        one_column(ColType::Scalar(Leaf::Int), cells, OutputFormat::Csv),
        vec![
            serde_json::json!(9_007_199_254_740_992i64),
            serde_json::json!(9_007_199_254_740_993i64),
            serde_json::json!(i64::MAX),
        ]
    );
}

#[test]
pub(crate) fn xlsx_reads_an_all_integral_float_column_as_integers() {
    assert_eq!(
        one_column(
            ColType::Scalar(Leaf::Float),
            vec![Cell::Float(3.0), Cell::Float(-2.0)],
            OutputFormat::Xlsx,
        ),
        vec![serde_json::json!(3), serde_json::json!(-2)]
    );
    assert_eq!(
        one_column(
            ColType::Scalar(Leaf::Float),
            vec![Cell::Float(3.0), Cell::Float(-2.0)],
            OutputFormat::Csv,
        ),
        vec![serde_json::json!(3.0), serde_json::json!(-2.0)]
    );

    let inside = vec![
        Cell::Float(EXCEL_EXACT_INT as f64),
        Cell::Float(-(EXCEL_EXACT_INT as f64)),
        Cell::Float(0.0),
    ];
    assert_eq!(
        one_column(ColType::Scalar(Leaf::Float), inside, OutputFormat::Xlsx),
        vec![
            serde_json::json!(9_007_199_254_740_992i64),
            serde_json::json!(-9_007_199_254_740_992i64),
            serde_json::json!(0),
        ],
        "an integral float inside the i64 range retypes without changing value"
    );

    let outside = vec![Cell::Float(9_223_372_036_854_775_808.0), Cell::Float(0.0)];
    assert_eq!(
        one_column(ColType::Scalar(Leaf::Float), outside, OutputFormat::Csv),
        vec![
            serde_json::json!(9_223_372_036_854_775_808.0f64),
            serde_json::json!(0.0),
        ],
        "CSV keeps a float that no i64 can hold as a float"
    );
}

#[test]
pub(crate) fn xlsx_reads_an_all_midnight_timestamp_column_as_dates() {
    let midnight = Cell::Timestamp(1_705_276_800_000_000);
    let noonish = Cell::Timestamp(1_705_314_600_000_000);
    assert_eq!(
        one_column(
            ColType::Scalar(Leaf::Timestamp),
            vec![midnight.clone()],
            OutputFormat::Xlsx,
        ),
        vec![Value::String("2024-01-15".to_string())]
    );
    assert_eq!(
        one_column(
            ColType::Scalar(Leaf::Timestamp),
            vec![midnight, noonish],
            OutputFormat::Xlsx,
        ),
        vec![
            Value::String("2024-01-15T00:00:00".to_string()),
            Value::String("2024-01-15T10:30:00".to_string()),
        ]
    );
}
