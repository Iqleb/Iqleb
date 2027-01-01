use chrono::{NaiveDate, NaiveTime};
use serde_json::Value;

use super::xml::{number, text_of};

pub(super) fn gpx_text(element: &str, value: &Value) -> Option<String> {
    Some(text_of(value))
        .filter(|text| fits(element, text))
        .or_else(|| {
            let text = number(value.as_f64()?);
            fits(element, &text).then_some(text)
        })
}

fn fits(element: &str, text: &str) -> bool {
    match element {
        "ele" | "geoidheight" | "hdop" | "vdop" | "pdop" | "ageofdgpsdata" => {
            decimal(text).is_some()
        }
        "magvar" => decimal(text).is_some_and(|degrees| (0.0..360.0).contains(&degrees)),
        "sat" | "number" => text.parse::<u64>().is_ok(),
        "fix" => matches!(text, "none" | "2d" | "3d" | "dgps" | "pps"),
        "time" => is_date_time(text),
        "link" => !text.trim().is_empty(),
        _ => true,
    }
}

fn decimal(text: &str) -> Option<f64> {
    text.parse()
        .ok()
        .filter(|_| !text.contains(|c: char| c.is_ascii_alphabetic()))
}

pub(super) fn is_kml_time(text: &str) -> bool {
    let date = without_zone(text);
    is_date_time(text)
        || ["", "-01", "-01-01"]
            .iter()
            .any(|rest| day(&format!("{date}{rest}")).is_some())
}

fn is_date_time(text: &str) -> bool {
    without_zone(text)
        .split_once('T')
        .is_some_and(|(date, clock)| day(date).is_some() && is_clock(clock))
}

fn without_zone(text: &str) -> &str {
    text.strip_suffix('Z')
        .or_else(|| {
            let (rest, zone) = text.split_at_checked(text.len().checked_sub(6)?)?;
            let clock = zone.strip_prefix(['+', '-'])?;
            (clock <= "14:00" && is_clock(&format!("{clock}:00"))).then_some(rest)
        })
        .unwrap_or(text)
}

fn day(date: &str) -> Option<NaiveDate> {
    let mut parts = date.rsplitn(3, '-');
    let day = digits(parts.next()?, 2)?;
    let month = digits(parts.next()?, 2)?;
    let year = parts.next()?;
    let unsigned = year.strip_prefix('-').unwrap_or(year);
    if unsigned.len() > 4 && unsigned.starts_with('0') {
        return None;
    }
    digits(unsigned, unsigned.len().max(4)).filter(|year| *year > 0)?;
    NaiveDate::from_ymd_opt(year.parse().ok()?, month, day)
}

fn is_clock(text: &str) -> bool {
    let (clock, fraction) = text.split_once('.').unwrap_or((text, "0"));
    let parts: Option<Vec<u32>> = clock.split(':').map(|part| digits(part, 2)).collect();
    let in_day = matches!(parts.as_deref(), Some([hour, minute, second])
        if NaiveTime::from_hms_opt(*hour, *minute, *second).is_some());
    let has_digits = !fraction.is_empty() && fraction.bytes().all(|byte| byte.is_ascii_digit());
    text == "24:00:00" || (in_day && has_digits)
}

fn digits(text: &str, count: usize) -> Option<u32> {
    (text.len() == count && text.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}
