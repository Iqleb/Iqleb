use arrow::compute::kernels::cast_utils::{string_to_datetime, Parser};
use arrow::datatypes::DataType;
use arrow::datatypes::{Date32Type, Float64Type, Int64Type};

use crate::types::{UiType, MAX_EXACT_FLOAT_INTEGER};

pub(super) const MICROS_PER_DAY: i64 = 86_400_000_000;

pub(super) fn is_strict(data_type: &DataType) -> bool {
    matches!(
        data_type,
        DataType::Date32 | DataType::Int64 | DataType::Float64 | DataType::Timestamp(..)
    )
}

pub(super) fn strictness_rank(data_type: &DataType) -> u8 {
    match data_type {
        DataType::Float64 => 0,
        DataType::Date32 => 2,
        _ => 1,
    }
}

pub(super) fn is_unsafe_integer(value: &str) -> bool {
    let trimmed = value.trim_ascii();
    let digits = trimmed.strip_prefix(['-', '+']).unwrap_or(trimmed);
    !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
        && digits
            .parse::<u64>()
            .map_or(true, |magnitude| magnitude > MAX_EXACT_FLOAT_INTEGER)
}

fn loses_float_range(value: &str, parsed: f64) -> bool {
    (parsed.is_infinite() && value.bytes().any(|b| b.is_ascii_digit()))
        || (parsed == 0.0
            && value
                .bytes()
                .take_while(|b| !matches!(b, b'e' | b'E'))
                .any(|b| matches!(b, b'1'..=b'9')))
}

pub(super) fn unpadded(value: &str) -> &str {
    value.trim_matches([' ', '\t'])
}

pub(super) fn is_padded(value: &str) -> bool {
    value.starts_with([' ', '\t']) || value.ends_with([' ', '\t'])
}

pub(crate) fn padded_number(value: &str) -> bool {
    is_padded(value) && (strict_int(value).is_some() || strict_float(value).is_some())
}

pub(super) fn unpadded_int(value: &str) -> Option<i64> {
    strict_int(value).filter(|_| !is_padded(value))
}

pub(super) fn unpadded_float(value: &str) -> Option<f64> {
    strict_float(value).filter(|_| !is_padded(value))
}

pub(super) fn strict_float(value: &str) -> Option<f64> {
    let value = unpadded(value);
    let parsed = Float64Type::parse(value)?;
    let trimmed = value.trim_ascii();
    (!is_unsafe_integer(value)
        && !loses_float_range(value, parsed)
        && !is_zero_padded(trimmed)
        && !is_unsigned_digits_after_plus(trimmed))
    .then_some(parsed)
}

pub(super) fn is_iso_date_shape(bytes: &[u8]) -> bool {
    bytes.len() == 10
        && bytes.iter().enumerate().all(|(at, b)| {
            if matches!(at, 4 | 7) {
                *b == b'-'
            } else {
                b.is_ascii_digit()
            }
        })
}

pub(super) fn is_clock_shape(bytes: &[u8]) -> bool {
    bytes.iter().enumerate().all(|(i, c)| {
        if matches!(i, 2 | 5) {
            *c == b':'
        } else {
            c.is_ascii_digit()
        }
    })
}

pub(super) fn is_iso_timestamp_shape(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() >= 16
        && is_iso_date_shape(&bytes[..10])
        && matches!(bytes[10], b'T' | b' ')
        && match bytes.len() {
            16 => is_clock_shape(&bytes[11..]),
            17..=18 => false,
            _ => {
                is_clock_shape(&bytes[11..19])
                    && match bytes.get(19) {
                        None => true,
                        Some(b'.') => bytes.get(20).is_some_and(u8::is_ascii_digit),
                        Some(b) => !b.is_ascii_digit(),
                    }
            }
        }
}

pub(super) fn strict_date(value: &str) -> Option<i32> {
    let bytes = value.as_bytes();
    if !is_iso_date_shape(bytes) {
        return None;
    }
    let number = |digits: &[u8]| {
        digits
            .iter()
            .fold(0, |total, digit| total * 10 + u32::from(digit - b'0'))
    };
    let year = i32::try_from(number(&bytes[..4])).ok()?;
    chrono::NaiveDate::from_ymd_opt(year, number(&bytes[5..7]), number(&bytes[8..]))
        .filter(|_| year >= 1)
        .map(Date32Type::from_naive_date)
}

pub(super) fn strict_int(value: &str) -> Option<i64> {
    let value = unpadded(value);
    let trimmed = value.trim_ascii();
    let digits = trimmed
        .strip_prefix(['-', '+'])
        .unwrap_or(trimmed)
        .as_bytes();
    if (digits.len() > 1 && digits[0] == b'0') || is_unsigned_digits_after_plus(trimmed) {
        None
    } else {
        Int64Type::parse(value)
    }
}

pub(super) fn strict_timestamp(value: &str) -> Option<i64> {
    if is_iso_date_shape(value.as_bytes()) {
        strict_date(value).map(|days| i64::from(days) * MICROS_PER_DAY)
    } else if !is_iso_timestamp_shape(value)
        || carries_zone_or_sub_micros(value)
        || has_leap_second(value)
        || value.starts_with("0000")
    {
        None
    } else if value.len() == 16 {
        let days = i64::from(strict_date(&value[..10])?);
        let (hours, minutes) = (clock_digits(value, 11), clock_digits(value, 14));
        (hours < 24 && minutes < 60).then_some(((days * 24 + hours) * 60 + minutes) * 60_000_000)
    } else {
        string_to_datetime(&chrono::Utc, value)
            .ok()
            .map(|parsed| parsed.timestamp_micros())
    }
}

pub(super) fn clock_digits(value: &str, at: usize) -> i64 {
    value[at..at + 2].parse().unwrap_or(99)
}

pub(super) fn rejects(data_type: &DataType, value: &str) -> bool {
    !value.is_empty()
        && match data_type {
            DataType::Int64 => strict_int(value).is_none(),
            DataType::Float64 => strict_float(value).is_none(),
            DataType::Boolean => {
                !value.eq_ignore_ascii_case("true") && !value.eq_ignore_ascii_case("false")
            }
            DataType::Date32 => strict_date(value).is_none(),
            DataType::Timestamp(..) => strict_timestamp(value).is_none(),
            _ => false,
        }
}

pub(super) fn is_unsigned_digits_after_plus(value: &str) -> bool {
    value
        .strip_prefix('+')
        .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
}

pub(super) fn rejects_sampled_value(ui: UiType, raw: &str) -> bool {
    match ui {
        UiType::Date => strict_date(raw).is_none(),
        UiType::Boolean => rejects(&DataType::Boolean, raw),
        UiType::Timestamp => strict_timestamp(raw).is_none(),
        _ => {
            let value = raw.trim();
            !value.is_empty()
                && ((ui == UiType::Integer && value.parse::<i64>().is_err())
                    || (ui == UiType::Float && strict_float(value).is_none())
                    || is_zero_padded(value))
        }
    }
}

pub(super) fn has_leap_second(raw: &str) -> bool {
    raw.trim().get(17..19) == Some("60")
}

pub(super) fn carries_zone_or_sub_micros(raw: &str) -> bool {
    let value = raw.trim();
    let Some(time) = value.get(11..) else {
        return false;
    };
    let fraction_digits = time.split_once('.').map_or(0, |(_, rest)| {
        rest.bytes().take_while(u8::is_ascii_digit).count()
    });
    let named_zone = value.contains('/')
        || value
            .bytes()
            .last()
            .is_some_and(|b| b.is_ascii_alphabetic() && !b.eq_ignore_ascii_case(&b'Z'));
    let offset = time
        .rfind(['+', '-'])
        .is_some_and(|at| time[at + 1..].bytes().any(|b| matches!(b, b'1'..=b'9')));
    fraction_digits > 6 || named_zone || offset
}

pub(super) fn carries_utc_marker(raw: &str) -> bool {
    raw.trim().get(11..).is_some_and(|time| {
        time.ends_with(['Z', 'z'])
            || time
                .rfind(['+', '-'])
                .is_some_and(|at| time[at + 1..].bytes().all(|b| matches!(b, b'0' | b':')))
    })
}

pub(super) fn is_zero_padded(value: &str) -> bool {
    let unsigned = value.strip_prefix(['-', '+']).unwrap_or(value).as_bytes();
    let whole = unsigned
        .iter()
        .position(|b| matches!(b, b'.' | b'e' | b'E'))
        .unwrap_or(unsigned.len());
    whole > 1 && unsigned[0] == b'0'
}
