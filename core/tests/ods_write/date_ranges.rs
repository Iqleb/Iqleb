use super::support::*;
use arrow::array::{ArrayRef, Date32Array, TimestampMicrosecondArray};
use std::sync::Arc;

#[test]
fn the_first_and_last_supported_days_are_written_and_the_days_beside_them_refused() {
    for (days, written) in [
        (-719_162, true),
        (-719_163, false),
        (2_932_896, true),
        (2_932_897, false),
    ] {
        let dir = tempfile::tempdir().unwrap();

        let result = from_arrow(
            dir.path(),
            vec![("d", Arc::new(Date32Array::from(vec![days])) as ArrayRef)],
        );

        assert_eq!(result.is_ok(), written, "{days}: {result:?}");
    }
}

#[test]
fn a_timestamp_outside_the_supported_years_is_refused() {
    for (micros, written) in [
        (253_402_300_799_999_999, true),
        (253_402_300_800_000_000, false),
        (-62_135_596_800_000_000, true),
        (-62_135_596_800_000_001, false),
    ] {
        let dir = tempfile::tempdir().unwrap();

        let result = from_arrow(
            dir.path(),
            vec![(
                "t",
                Arc::new(TimestampMicrosecondArray::from(vec![micros])) as ArrayRef,
            )],
        );

        assert_eq!(result.is_ok(), written, "{micros}: {result:?}");
    }
}

#[test]
fn a_date_outside_the_supported_years_is_refused_advising_the_formats_that_hold_it() {
    for (days, value) in [(3_000_000, "10183-09-21"), (-800_000, "-0221-09-04")] {
        let dir = tempfile::tempdir().unwrap();

        let error = from_arrow(
            dir.path(),
            vec![("d", Arc::new(Date32Array::from(vec![days])) as ArrayRef)],
        )
        .unwrap_err();

        refusal(
            &error,
            &dir.path().join("out.ods"),
            &format!("ODS output supports dates from 0001-01-01 through 9999-12-31; column 'd' contains {value}. Convert to Parquet or Arrow IPC instead."),
        );
    }
}

#[test]
fn a_timestamp_outside_the_supported_years_is_refused_advising_the_formats_that_hold_it() {
    for (micros, value) in [
        (253_402_300_800_000_000, "10000-01-01T00:00:00"),
        (-62_135_596_800_000_001, "0000-12-31T23:59:59.999999"),
        (-62_167_219_200_000_001, "-0001-12-31T23:59:59.999999"),
    ] {
        let dir = tempfile::tempdir().unwrap();

        let error = from_arrow(
            dir.path(),
            vec![(
                "t",
                Arc::new(TimestampMicrosecondArray::from(vec![micros])) as ArrayRef,
            )],
        )
        .unwrap_err();

        refusal(
            &error,
            &dir.path().join("out.ods"),
            &format!("ODS output supports dates from 0001-01-01 through 9999-12-31; column 't' contains {value}. Convert to Parquet or Arrow IPC instead."),
        );
    }
}
