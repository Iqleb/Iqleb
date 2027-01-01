use arrow::array::{Array, ArrayRef, AsArray, StringArray};
use arrow::compute::cast;
use arrow::datatypes::{DataType, Int64Type, IntervalMonthDayNanoType, IntervalUnit, TimeUnit};
use arrow::error::ArrowError;
use std::sync::Arc;

use crate::read::decoded_type;

const NANOS_PER_SECOND: i128 = 1_000_000_000;
const NANOS_PER_MILLI: i128 = 1_000_000;

pub(crate) fn iso_8601_column(array: &dyn Array) -> Result<ArrayRef, ArrowError> {
    let decoded = decoded_type(array.data_type());
    if decoded != array.data_type() {
        return iso_8601_column(cast(array, decoded)?.as_ref());
    }
    let text: StringArray = match decoded {
        DataType::FixedSizeBinary(12) => array
            .as_fixed_size_binary()
            .iter()
            .map(|bytes| bytes.map(months_days_millis_bytes))
            .collect(),
        DataType::Interval(_) => cast(array, &DataType::Interval(IntervalUnit::MonthDayNano))?
            .as_primitive::<IntervalMonthDayNanoType>()
            .iter()
            .map(|value| {
                value.map(|value| {
                    iso_8601(
                        value.months.into(),
                        value.days.into(),
                        value.nanoseconds.into(),
                    )
                })
            })
            .collect(),
        DataType::Duration(unit) => {
            let nanos_per_unit = match unit {
                TimeUnit::Second => NANOS_PER_SECOND,
                TimeUnit::Millisecond => NANOS_PER_MILLI,
                TimeUnit::Microsecond => 1_000,
                TimeUnit::Nanosecond => 1,
            };
            cast(array, &DataType::Int64)?
                .as_primitive::<Int64Type>()
                .iter()
                .map(|value| value.map(|value| iso_8601(0, 0, i128::from(value) * nanos_per_unit)))
                .collect()
        }
        other => {
            return Err(ArrowError::CastError(format!(
                "{other} is not an interval or a duration"
            )))
        }
    };
    Ok(Arc::new(text))
}

pub(crate) fn iso_8601_months_days_millis(months: u32, days: u32, millis: u32) -> String {
    iso_8601(
        months.into(),
        days.into(),
        i128::from(millis) * NANOS_PER_MILLI,
    )
}

fn months_days_millis_bytes(bytes: &[u8]) -> String {
    let part = |at: usize| {
        u32::from_le_bytes(
            bytes[at..at + 4]
                .try_into()
                .expect("a fixed-size binary of 12 bytes holds three u32 parts"),
        )
    };
    iso_8601_months_days_millis(part(0), part(4), part(8))
}

fn iso_8601(months: i64, days: i64, nanos: i128) -> String {
    let negative = months <= 0 && days <= 0 && nanos <= 0 && (months, days, nanos) != (0, 0, 0);
    let (months, days, nanos) = if negative {
        (-months, -days, -nanos)
    } else {
        (months, days, nanos)
    };
    let seconds = nanos / NANOS_PER_SECOND;
    let whole = seconds % 60;
    let fraction = format!("{:09}", (nanos % NANOS_PER_SECOND).unsigned_abs());
    let fraction = fraction.trim_end_matches('0');
    let second = if fraction.is_empty() {
        part(whole, 'S')
    } else if nanos < 0 && whole == 0 {
        format!("-0.{fraction}S")
    } else {
        format!("{whole}.{fraction}S")
    };
    let date = part(months / 12, 'Y') + &part(months % 12, 'M') + &part(days, 'D');
    let time = part(seconds / 3_600, 'H') + &part(seconds / 60 % 60, 'M') + &second;
    let sign = if negative { "-" } else { "" };
    match (date.is_empty(), time.is_empty()) {
        (true, true) => "PT0S".to_string(),
        (false, true) => format!("{sign}P{date}"),
        _ => format!("{sign}P{date}T{time}"),
    }
}

fn part(count: impl Into<i128>, designator: char) -> String {
    match count.into() {
        0 => String::new(),
        count => format!("{count}{designator}"),
    }
}
