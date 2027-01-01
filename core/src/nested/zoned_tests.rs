use super::tests::field;
use super::*;
use crate::IqlebError;
use arrow::array::{ArrayRef, AsArray};
use arrow::array::{StructArray, TimestampMicrosecondArray};
use arrow::datatypes::TimeUnit;
use serde_json::Value;
use std::path::Path;
use std::sync::Arc;

fn zoned_member(value: i64, unit: TimeUnit, zone: &str) -> ArrayRef {
    use arrow::array::{TimestampMillisecondArray, TimestampNanosecondArray, TimestampSecondArray};
    let array: ArrayRef = match unit {
        TimeUnit::Second => Arc::new(TimestampSecondArray::from(vec![value]).with_timezone(zone)),
        TimeUnit::Millisecond => {
            Arc::new(TimestampMillisecondArray::from(vec![value]).with_timezone(zone))
        }
        TimeUnit::Microsecond => {
            Arc::new(TimestampMicrosecondArray::from(vec![value]).with_timezone(zone))
        }
        TimeUnit::Nanosecond => {
            Arc::new(TimestampNanosecondArray::from(vec![value]).with_timezone(zone))
        }
    };
    Arc::new(StructArray::from(vec![field("ts", array)]))
}

fn rendered_ts(array: &ArrayRef) -> Result<String, IqlebError> {
    let cells = nested_to_json_string(array, Path::new("zoned.parquet"), "x")?;
    let text = cells.as_string::<i32>().value(0).to_string();
    let value: Value = serde_json::from_str(&text).unwrap();
    Ok(value["ts"].as_str().unwrap().to_string())
}

#[test]
fn a_zoned_timestamp_with_a_seconds_offset_is_written_as_the_exact_utc_instant() {
    let kolkata = zoned_member(-5_364_662_400_000, TimeUnit::Millisecond, "Asia/Kolkata");
    assert_eq!(rendered_ts(&kolkata).unwrap(), "1800-01-01T00:00:00Z");
    let berlin = zoned_member(-2_000_000_000, TimeUnit::Second, "Europe/Berlin");
    assert_eq!(rendered_ts(&berlin).unwrap(), "1906-08-16T21:26:40+01:00");
    let tokyo = zoned_member(-3_000_000_000_000_001, TimeUnit::Microsecond, "Asia/Tokyo");
    assert_eq!(rendered_ts(&tokyo).unwrap(), "1874-12-07T18:39:59.999999Z");
}

#[test]
fn zoned_timestamps_identify_the_stored_instant_in_every_unit_and_zone() {
    let units = [
        (TimeUnit::Second, 1_i64),
        (TimeUnit::Millisecond, 1_000),
        (TimeUnit::Microsecond, 1_000_000),
        (TimeUnit::Nanosecond, 1_000_000_000),
    ];
    let zones = [
        "UTC",
        "+05:30",
        "Asia/Kolkata",
        "America/New_York",
        "Europe/Berlin",
        "Asia/Tokyo",
        "Pacific/Apia",
        "Australia/Lord_Howe",
    ];
    let seconds = [
        -2_208_988_800_i64,
        -5_364_662_400,
        -2_177_452_801,
        -2_208_988_800 + 1,
        0,
        1_710_054_000,
        1_730_620_800,
        253_402_214_400,
    ];
    for (unit, per_second) in units {
        for zone in zones {
            for secs in seconds {
                let Some(value) = secs.checked_mul(per_second) else {
                    continue;
                };
                let text = rendered_ts(&zoned_member(value, unit, zone)).unwrap();
                let parsed = chrono::DateTime::parse_from_rfc3339(&text).unwrap();
                assert_eq!(parsed.timestamp(), secs, "{zone} {unit:?} {secs}: {text}");
            }
        }
    }
}

#[test]
fn a_zoned_timestamp_whose_text_year_would_be_signed_is_refused_with_its_column() {
    for (value, zone) in [
        (253_402_300_799_000_i64, "Asia/Kolkata"),
        (253_402_300_800_000, "UTC"),
        (-62_167_219_201_000, "UTC"),
        (-62_167_219_200_000, "UTC"),
        (-62_135_596_800_000, "-05:00"),
        (-62_167_219_200_000, "America/New_York"),
    ] {
        let err = rendered_ts(&zoned_member(value, TimeUnit::Millisecond, zone)).unwrap_err();
        assert_eq!(err.kind(), "temporal-out-of-range", "{zone} {value}");
        assert!(
            err.to_string().contains("column 'x.ts'"),
            "{zone} {value}: {err}"
        );
    }
}

#[test]
fn zoned_timestamps_with_whole_minute_offsets_keep_their_local_text() {
    for (value, unit, zone, expected) in [
        (
            1_700_000_000_123_i64,
            TimeUnit::Millisecond,
            "UTC",
            "2023-11-14T22:13:20.123Z",
        ),
        (
            1_700_000_000,
            TimeUnit::Second,
            "+05:30",
            "2023-11-15T03:43:20+05:30",
        ),
        (
            0,
            TimeUnit::Nanosecond,
            "America/New_York",
            "1969-12-31T19:00:00-05:00",
        ),
        (
            -62_135_596_800_000_000,
            TimeUnit::Microsecond,
            "UTC",
            "0001-01-01T00:00:00Z",
        ),
        (
            253_402_300_799,
            TimeUnit::Second,
            "UTC",
            "9999-12-31T23:59:59Z",
        ),
    ] {
        assert_eq!(
            rendered_ts(&zoned_member(value, unit, zone)).unwrap(),
            expected
        );
    }
}

#[test]
fn a_date64_leaf_beside_a_decimal_prints_the_calendar_date() {
    use arrow::array::{Date64Array, Decimal128Array};
    let array: ArrayRef = Arc::new(StructArray::from(vec![
        field("d", Arc::new(Date64Array::from(vec![259_205_000, -1]))),
        field(
            "n",
            Arc::new(
                Decimal128Array::from(vec![150, 150])
                    .with_precision_and_scale(5, 2)
                    .unwrap(),
            ),
        ),
    ]));
    let cells = nested_to_json_string(&array, Path::new("d.parquet"), "x").unwrap();
    assert_eq!(
        cells.as_string::<i32>().value(0),
        r#"{"d":"1970-01-04","n":1.50}"#
    );
    assert_eq!(
        cells.as_string::<i32>().value(1),
        r#"{"d":"1969-12-31","n":1.50}"#
    );
}

#[test]
fn a_refused_zoned_timestamp_names_its_unit_value_and_column() {
    for (value, unit, label) in [
        (253_402_300_800_i64, TimeUnit::Second, "Timestamp(Second)"),
        (
            253_402_300_800_000,
            TimeUnit::Millisecond,
            "Timestamp(Millisecond)",
        ),
        (
            253_402_300_800_000_000,
            TimeUnit::Microsecond,
            "Timestamp(Microsecond)",
        ),
    ] {
        let err = rendered_ts(&zoned_member(value, unit, "UTC")).unwrap_err();
        assert_eq!(
            err.to_string(),
            format!(
                "Non-null {label} value {value} in column 'x.ts' of 'zoned.parquet' is outside Iqleb's supported calendar range and cannot be represented without changing it to null or blank."
            )
        );
    }
}
