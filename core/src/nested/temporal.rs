use arrow::array::{Array, ArrayRef, AsArray, StringBuilder};
use arrow::datatypes::{DataType, TimeUnit};
use arrow::temporal_conversions::{
    date32_to_datetime as arrow_date32_to_datetime,
    timestamp_us_to_datetime as arrow_timestamp_us_to_datetime,
};
use arrow::util::display::{ArrayFormatter, FormatOptions};
use std::path::Path;
use std::sync::Arc;

use crate::{Detail, IqlebError};

const MAX_PREALLOCATED_CELLS: usize = 1 << 16;

pub(crate) fn render_date32(
    value: i32,
    path: &Path,
    column: &str,
) -> Result<chrono::NaiveDateTime, IqlebError> {
    arrow_date32_to_datetime(value)
        .ok_or_else(|| temporal_out_of_range(path, column, "Date32", value))
}

pub(crate) fn render_text_date32(
    value: i32,
    path: &Path,
    column: &str,
) -> Result<chrono::NaiveDateTime, IqlebError> {
    let rendered = render_date32(value, path, column)?;
    within_text_years(rendered, || {
        temporal_out_of_range(path, column, "Date32", value)
    })
}

pub(crate) fn render_text_timestamp_us(
    value: i64,
    path: &Path,
    column: &str,
) -> Result<chrono::NaiveDateTime, IqlebError> {
    let rendered = render_timestamp_us(value, path, column)?;
    within_text_years(rendered, || {
        temporal_out_of_range(path, column, "Timestamp(Microsecond)", value)
    })
}

fn within_text_years(
    rendered: chrono::NaiveDateTime,
    refusal: impl FnOnce() -> IqlebError,
) -> Result<chrono::NaiveDateTime, IqlebError> {
    if (1..=9999).contains(&chrono::Datelike::year(&rendered)) {
        Ok(rendered)
    } else {
        Err(refusal())
    }
}

pub(crate) fn render_timestamp_us(
    value: i64,
    path: &Path,
    column: &str,
) -> Result<chrono::NaiveDateTime, IqlebError> {
    arrow_timestamp_us_to_datetime(value)
        .ok_or_else(|| temporal_out_of_range(path, column, "Timestamp(Microsecond)", value))
}

pub(crate) fn time_to_text(
    source: &ArrayRef,
    path: &Path,
    column: &str,
    marked: bool,
) -> Result<ArrayRef, IqlebError> {
    let out_of_range = |e| IqlebError::ValueOutOfRange {
        column: column.to_string(),
        also: Vec::new(),
        rejected: Vec::new(),
        detail: Detail::foreign(e),
    };
    if times_within_day(source.as_ref()) {
        return arrow::compute::cast(source, &DataType::Utf8).map_err(out_of_range);
    }
    let formatter =
        ArrayFormatter::try_new(source.as_ref(), &FormatOptions::new()).map_err(out_of_range)?;
    let mut cells = StringBuilder::with_capacity(
        source.len().min(MAX_PREALLOCATED_CELLS),
        source.len().min(MAX_PREALLOCATED_CELLS) * 16,
    );
    for row in 0..source.len() {
        match check_time(source.as_ref(), row, path, column) {
            Ok(()) if source.is_null(row) => cells.append_null(),
            Ok(()) => {
                cells.append_value(formatter.value(row).try_to_string().map_err(out_of_range)?)
            }
            Err(IqlebError::TemporalOutOfRange { value, .. }) if marked => {
                cells.append_value(format!("{value}{}", crate::stats::OUT_OF_RANGE_MARKER));
            }
            Err(e) => return Err(e),
        }
    }
    Ok(Arc::new(cells.finish()))
}

fn times_within_day(array: &dyn Array) -> bool {
    use arrow::datatypes::{
        Time32MillisecondType, Time32SecondType, Time64MicrosecondType, Time64NanosecondType,
    };

    macro_rules! within {
        ($ty:ty, $per_day:expr) => {
            array
                .as_primitive::<$ty>()
                .values()
                .iter()
                .all(|&v| (i64::from(v) as u64) < $per_day)
        };
    }
    match array.data_type() {
        DataType::Time32(TimeUnit::Second) => within!(Time32SecondType, 86_400),
        DataType::Time32(TimeUnit::Millisecond) => within!(Time32MillisecondType, 86_400_000),
        DataType::Time64(TimeUnit::Microsecond) => within!(Time64MicrosecondType, 86_400_000_000),
        DataType::Time64(TimeUnit::Nanosecond) => within!(Time64NanosecondType, 86_400_000_000_000),
        _ => true,
    }
}

pub(super) fn check_time(
    array: &dyn Array,
    row: usize,
    path: &Path,
    column: &str,
) -> Result<(), IqlebError> {
    use arrow::datatypes::{
        Time32MillisecondType, Time32SecondType, Time64MicrosecondType, Time64NanosecondType,
    };

    if array.is_null(row) {
        return Ok(());
    }
    let (value, per_day, datatype, unit) = match array.data_type() {
        DataType::Time32(TimeUnit::Second) => (
            i64::from(array.as_primitive::<Time32SecondType>().value(row)),
            86_400,
            "Time32(Second)",
            "s",
        ),
        DataType::Time32(TimeUnit::Millisecond) => (
            i64::from(array.as_primitive::<Time32MillisecondType>().value(row)),
            86_400_000,
            "Time32(Millisecond)",
            "ms",
        ),
        DataType::Time64(TimeUnit::Microsecond) => (
            array.as_primitive::<Time64MicrosecondType>().value(row),
            86_400_000_000,
            "Time64(Microsecond)",
            "us",
        ),
        DataType::Time64(TimeUnit::Nanosecond) => (
            array.as_primitive::<Time64NanosecondType>().value(row),
            86_400_000_000_000,
            "Time64(Nanosecond)",
            "ns",
        ),
        _ => return Ok(()),
    };
    if (0..per_day).contains(&value) {
        Ok(())
    } else {
        Err(temporal_out_of_range(
            path,
            column,
            datatype,
            format!("{value} {unit}"),
        ))
    }
}

pub(super) fn temporal_out_of_range(
    path: &Path,
    column: &str,
    datatype: &'static str,
    value: impl ToString,
) -> IqlebError {
    IqlebError::TemporalOutOfRange {
        path: path.display().to_string(),
        column: column.to_string(),
        datatype,
        value: value.to_string(),
    }
}

pub(super) fn text_year(year: i32) -> bool {
    (1..=9999).contains(&year)
}

pub(super) fn zoned_raw(array: &dyn Array, row: usize, unit: &TimeUnit) -> (i64, &'static str) {
    use arrow::datatypes::{
        TimestampMicrosecondType, TimestampMillisecondType, TimestampNanosecondType,
        TimestampSecondType,
    };
    match unit {
        TimeUnit::Second => (
            array.as_primitive::<TimestampSecondType>().value(row),
            "Timestamp(Second)",
        ),
        TimeUnit::Millisecond => (
            array.as_primitive::<TimestampMillisecondType>().value(row),
            "Timestamp(Millisecond)",
        ),
        TimeUnit::Microsecond => (
            array.as_primitive::<TimestampMicrosecondType>().value(row),
            "Timestamp(Microsecond)",
        ),
        TimeUnit::Nanosecond => (
            array.as_primitive::<TimestampNanosecondType>().value(row),
            "Timestamp(Nanosecond)",
        ),
    }
}

pub(super) fn split_instant(value: i64, unit: &TimeUnit) -> (i64, u32) {
    let per_second: i64 = match unit {
        TimeUnit::Second => 1,
        TimeUnit::Millisecond => 1_000,
        TimeUnit::Microsecond => 1_000_000,
        TimeUnit::Nanosecond => 1_000_000_000,
    };
    let nanos = value.rem_euclid(per_second) * (1_000_000_000 / per_second);
    (value.div_euclid(per_second), nanos as u32)
}

const END_OF_ZONE_RULES_SECONDS: i64 = 4_102_444_800;
const FOLD_FIRST_YEAR: i32 = 2088;
const FOLD_LAST_YEAR: i32 = 2099;

pub(super) fn zone_offset_seconds(
    zone: &arrow::array::timezone::Tz,
    utc: chrono::DateTime<chrono::Utc>,
) -> i32 {
    use chrono::{Offset, TimeZone};

    let offset_at = |at: &chrono::DateTime<chrono::Utc>| {
        zone.offset_from_utc_datetime(&at.naive_utc())
            .fix()
            .local_minus_utc()
    };
    if utc.timestamp() < END_OF_ZONE_RULES_SECONDS {
        return offset_at(&utc);
    }
    folded_into_rules(utc).map_or_else(|| offset_at(&utc), |folded| offset_at(&folded))
}

fn fold_target_years() -> &'static [[Option<i32>; 7]; 2] {
    use chrono::Datelike;

    static TARGETS: std::sync::OnceLock<[[Option<i32>; 7]; 2]> = std::sync::OnceLock::new();
    TARGETS.get_or_init(|| {
        let mut targets = [[None; 7]; 2];
        for year in FOLD_FIRST_YEAR..=FOLD_LAST_YEAR {
            for (anchor, month) in [1, 3].into_iter().enumerate() {
                let weekday = chrono::NaiveDate::from_ymd_opt(year, month, 1)
                    .expect("the first of a month exists")
                    .weekday()
                    .num_days_from_monday();
                targets[anchor][weekday as usize] = Some(year);
            }
        }
        targets
    })
}

fn folded_into_rules(utc: chrono::DateTime<chrono::Utc>) -> Option<chrono::DateTime<chrono::Utc>> {
    use chrono::Datelike;

    let from_march = utc.month() >= 3 || (utc.month() == 2 && utc.day() == 29);
    let month = if from_march { 3 } else { 1 };
    let anchor = chrono::NaiveDate::from_ymd_opt(utc.year(), month, 1)?;
    let weekday = anchor.weekday().num_days_from_monday() as usize;
    let target = fold_target_years()[usize::from(from_march)][weekday]?;
    let target = chrono::NaiveDate::from_ymd_opt(target, month, 1)?;
    let shift_days = i64::from(anchor.num_days_from_ce() - target.num_days_from_ce());
    chrono::DateTime::from_timestamp(
        utc.timestamp() - shift_days * 86_400,
        utc.timestamp_subsec_nanos(),
    )
}

#[cfg(test)]
mod tests;
