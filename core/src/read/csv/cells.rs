use super::precision::changes_digits;
use super::strict::{
    carries_utc_marker, is_padded, strict_float, strict_int, strict_timestamp, MICROS_PER_DAY,
};

const PLAIN_DIGITS: usize = 15;
const TENS: [f64; PLAIN_DIGITS + 1] = [
    1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15,
];

fn digits(bytes: &[u8]) -> Option<u64> {
    let (mut value, mut invalid) = (0u64, false);
    for &byte in bytes {
        let digit = byte.wrapping_sub(b'0');
        invalid |= digit > 9;
        value = value.wrapping_mul(10).wrapping_add(u64::from(digit));
    }
    (!invalid).then_some(value)
}

fn unsigned(bytes: &[u8]) -> (bool, &[u8]) {
    match bytes {
        [b'-', rest @ ..] => (true, rest),
        _ => (false, bytes),
    }
}

fn plain_int(bytes: &[u8]) -> Option<i64> {
    let (negative, whole) = unsigned(bytes);
    if !(1..=18).contains(&whole.len()) || (whole.len() > 1 && whole[0] == b'0') {
        return None;
    }
    let value = digits(whole)? as i64;
    Some(if negative { -value } else { value })
}

fn text(cell: &[u8], refuses_padding: impl Fn() -> bool) -> Option<&str> {
    std::str::from_utf8(cell)
        .ok()
        .filter(|cell| !(is_padded(cell) && refuses_padding()))
}

pub(super) fn int(cell: &[u8], refuses_padding: impl Fn() -> bool) -> Option<i64> {
    plain_int(cell).or_else(|| strict_int(text(cell, refuses_padding)?))
}

fn plain_float(bytes: &[u8]) -> Option<f64> {
    let (negative, number) = unsigned(bytes);
    if number.len() > PLAIN_DIGITS {
        return None;
    }
    let (mut value, mut dot, mut invalid) = (0u64, number.len(), false);
    for (at, &byte) in number.iter().enumerate() {
        let digit = byte.wrapping_sub(b'0');
        if digit <= 9 {
            value = value * 10 + u64::from(digit);
        } else if byte == b'.' && dot == number.len() {
            dot = at;
        } else {
            invalid = true;
        }
    }
    let scale = (number.len() - dot).saturating_sub(1);
    if invalid || dot == 0 || dot + 1 == number.len() || (dot > 1 && number[0] == b'0') {
        return None;
    }
    let value = value as f64 / TENS[scale];
    Some(if negative { -value } else { value })
}

pub(super) fn float(cell: &[u8], refuses_padding: impl Fn() -> bool) -> (Option<f64>, bool) {
    if let Some(value) = plain_float(cell) {
        return (Some(value), false);
    }
    let Some(cell) = text(cell, refuses_padding) else {
        return (None, false);
    };
    let value = strict_float(cell);
    (
        value,
        value.is_some_and(|value| changes_digits(cell, value)),
    )
}

fn pair(bytes: &[u8], at: usize) -> Option<u32> {
    let (tens, ones) = (
        bytes[at].wrapping_sub(b'0'),
        bytes[at + 1].wrapping_sub(b'0'),
    );
    (tens <= 9 && ones <= 9).then(|| u32::from(tens) * 10 + u32::from(ones))
}

const MONTH_DAYS: [u8; 13] = [0, 31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
const DAYS_BEFORE_EPOCH: i32 = 719_468;

fn plain_date(bytes: &[u8; 10]) -> Option<i32> {
    if bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let year = pair(bytes, 0)? * 100 + pair(bytes, 2)?;
    let (month, day) = (pair(bytes, 5)?, pair(bytes, 8)?);
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let length = *MONTH_DAYS.get(month as usize)?;
    if year == 0 || day == 0 || day > u32::from(length) + u32::from(leap && month == 2) {
        return None;
    }
    let (from_march, march_year) = if month > 2 {
        (month - 3, year)
    } else {
        (month + 9, year - 1)
    };
    let days = march_year * 365 + march_year / 4 - march_year / 100
        + march_year / 400
        + (153 * from_march + 2) / 5
        + day
        - 1;
    Some(days as i32 - DAYS_BEFORE_EPOCH)
}

pub(super) fn date(cell: &[u8]) -> Option<i32> {
    plain_date(cell.try_into().ok()?)
}

fn plain_timestamp(bytes: &[u8]) -> Option<i64> {
    let (day, clock) = bytes.split_first_chunk::<10>()?;
    let clock: &[u8] = match clock {
        [b'T' | b' ', clock @ ..] => clock,
        _ => return None,
    };
    if clock.len() < 8 || clock[2] != b':' || clock[5] != b':' {
        return None;
    }
    let (hours, minutes, seconds) = (pair(clock, 0)?, pair(clock, 3)?, pair(clock, 6)?);
    if hours > 23 || minutes > 59 || seconds > 59 {
        return None;
    }
    let micros = match &clock[8..] {
        [] => 0,
        [b'.', fraction @ ..] if (1..=6).contains(&fraction.len()) => {
            digits(fraction)? as i64 * 10i64.pow(6 - fraction.len() as u32)
        }
        _ => return None,
    };
    let seconds = i64::from((hours * 60 + minutes) * 60 + seconds);
    Some(i64::from(plain_date(day)?) * MICROS_PER_DAY + seconds * 1_000_000 + micros)
}

pub(super) fn timestamp(cell: &[u8]) -> (Option<i64>, bool) {
    if let Some(value) = plain_timestamp(cell) {
        return (Some(value), false);
    }
    match std::str::from_utf8(cell) {
        Ok(cell) => (strict_timestamp(cell), carries_utc_marker(cell)),
        Err(_) => (None, false),
    }
}

pub(super) fn boolean(cell: &[u8]) -> Option<bool> {
    if cell.eq_ignore_ascii_case(b"true") {
        Some(true)
    } else {
        cell.eq_ignore_ascii_case(b"false").then_some(false)
    }
}
