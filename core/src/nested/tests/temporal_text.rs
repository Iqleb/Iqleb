use super::support::rendered_directly;
use super::*;
use arrow::array::{TimestampMillisecondArray, TimestampNanosecondArray, TimestampSecondArray};

#[test]
fn both_json_renderers_write_a_timestamp_with_the_fraction_digits_it_needs() {
    let array: ArrayRef = Arc::new(TimestampMicrosecondArray::from(vec![
        -62_135_596_800_000_000,
        1_700_000_000_120_000,
        1_700_000_000_000_001,
        253_402_300_799_999_999,
    ]));
    for (row, text) in [
        r#""0001-01-01T00:00:00""#,
        r#""2023-11-14T22:13:20.120""#,
        r#""2023-11-14T22:13:20.000001""#,
        r#""9999-12-31T23:59:59.999999""#,
    ]
    .into_iter()
    .enumerate()
    {
        let value = array_value_to_json(array.as_ref(), row, Path::new("in.parquet"), "at");
        assert_eq!(value.unwrap().to_string(), text);
        assert_eq!(rendered_directly(&array, row), text);
    }
}

#[test]
fn a_timestamp_of_every_unit_renders_with_the_fraction_digits_it_needs() {
    let cases: [(ArrayRef, &[&str]); 4] = [
        (
            Arc::new(TimestampSecondArray::from(vec![
                -62_135_596_800,
                -1,
                253_402_300_799,
            ])),
            &[
                "0001-01-01T00:00:00",
                "1969-12-31T23:59:59",
                "9999-12-31T23:59:59",
            ],
        ),
        (
            Arc::new(TimestampMillisecondArray::from(vec![
                -62_135_596_800_000,
                -1,
                253_402_300_799_999,
            ])),
            &[
                "0001-01-01T00:00:00",
                "1969-12-31T23:59:59.999",
                "9999-12-31T23:59:59.999",
            ],
        ),
        (
            Arc::new(TimestampMicrosecondArray::from(vec![-1])),
            &["1969-12-31T23:59:59.999999"],
        ),
        (
            Arc::new(TimestampNanosecondArray::from(vec![
                -1,
                1_700_000_000_000_000_001,
            ])),
            &[
                "1969-12-31T23:59:59.999999999",
                "2023-11-14T22:13:20.000000001",
            ],
        ),
    ];
    for (array, texts) in cases {
        for (row, text) in texts.iter().enumerate() {
            assert_eq!(rendered_directly(&array, row), format!("\"{text}\""));
        }
    }
}

#[test]
fn a_timestamp_outside_the_text_years_is_refused_in_its_stored_unit() {
    let before = -62_135_596_801_i64;
    let after = 253_402_300_800_i64;
    for seconds in [before, after] {
        let cases: [(ArrayRef, &str, i64); 3] = [
            (
                Arc::new(TimestampSecondArray::from(vec![seconds])),
                "Timestamp(Second)",
                seconds,
            ),
            (
                Arc::new(TimestampMillisecondArray::from(vec![seconds * 1_000])),
                "Timestamp(Millisecond)",
                seconds * 1_000,
            ),
            (
                Arc::new(TimestampMicrosecondArray::from(vec![seconds * 1_000_000])),
                "Timestamp(Microsecond)",
                seconds * 1_000_000,
            ),
        ];
        for (array, stored_type, stored) in cases {
            let array = one_member(array);
            let path = Path::new("in.arrow");
            let refused = nested_to_json_cells(&array, path, "at", false).unwrap_err();
            let IqlebError::TemporalOutOfRange {
                column,
                datatype,
                value,
                ..
            } = refused
            else {
                panic!("{refused}");
            };
            assert_eq!(
                (column.as_str(), datatype, value),
                ("at.v", stored_type, stored.to_string())
            );
            let marked = nested_to_json_cells(&array, path, "at", true).unwrap();
            assert_eq!(
                marked.as_string::<i32>().value(0),
                format!("{stored}{}", crate::stats::OUT_OF_RANGE_MARKER)
            );
        }
    }
}
