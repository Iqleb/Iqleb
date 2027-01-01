use chrono::{DateTime, NaiveDate};

use crate::model::Cell;

pub(crate) const US_PER_DAY: i64 = 86_400_000_000;
const MS_PER_DAY: i64 = 86_400_000;
const MAX_EXCEL_SERIAL: f64 = 2_958_466.0;

fn to_serial(us: i64) -> f64 {
    let dt = DateTime::from_timestamp_micros(us)
        .expect("generated timestamps stay inside chrono's range")
        .naive_utc();
    let epoch = NaiveDate::from_ymd_opt(1899, 12, 31).expect("1899-12-31");
    let mut days = (dt.date() - epoch).num_days() as f64;
    if days > 59.0 {
        days += 1.0;
    }
    let serial = days + us.rem_euclid(US_PER_DAY) as f64 / US_PER_DAY as f64;
    if serial >= MAX_EXCEL_SERIAL {
        return f64::from_bits(MAX_EXCEL_SERIAL.to_bits() - 1);
    }
    serial
}

fn from_serial(serial: f64, units_per_day: i64) -> i64 {
    let epoch = NaiveDate::from_ymd_opt(1899, 12, 31).expect("1899-12-31");
    let mut days = serial.floor();
    if days > 60.0 {
        days -= 1.0;
    }
    let date = epoch
        .checked_add_signed(chrono::TimeDelta::days(days as i64))
        .expect("the serial came from a real date");
    let midnight_us = date
        .and_hms_opt(0, 0, 0)
        .expect("midnight exists")
        .and_utc()
        .timestamp_micros();
    let units_of_day = ((serial - serial.floor()) * units_per_day as f64).round() as i64;
    midnight_us + units_of_day * (US_PER_DAY / units_per_day)
}

fn rounded_stored_serials(whole_ms: f64, digits: usize) -> Vec<f64> {
    let exact = format!("{whole_ms:.*e}", digits - 1).parse().ok();
    let shortest = format!("{whole_ms:e}");
    let (mantissa, exponent) = shortest.split_once('e').unwrap_or((&shortest, "0"));
    let all: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let cascaded = all
        .parse::<u128>()
        .ok()
        .zip(exponent.parse::<i32>().ok())
        .and_then(|(mut head, exponent)| {
            for _ in digits..all.len() {
                head = head / 10 + u128::from(head % 10 >= 5);
            }
            let place = exponent - (all.len().min(digits) as i32 - 1);
            format!("{head}e{place}").parse().ok()
        });
    exact.into_iter().chain(cascaded).collect()
}

fn is_a_whole_millisecond_to_the_stored_double(serial: f64, day: f64, ms: i64) -> bool {
    if serial.abs() < 65_536.0 {
        return ((serial - day) * US_PER_DAY as f64).round() as i64 % 1_000 == 0;
    }
    let whole_ms = day + ms as f64 / MS_PER_DAY as f64;
    let spacing = f64::from_bits(serial.abs().to_bits() + 1) - serial.abs();
    whole_ms < MAX_EXCEL_SERIAL && (serial - whole_ms).abs() <= spacing
}

fn written_as_stored_millisecond(serial: f64) -> bool {
    let day = serial.floor();
    let ms = ((serial - day) * MS_PER_DAY as f64).round() as i64;
    if is_a_whole_millisecond_to_the_stored_double(serial, day, ms) {
        return true;
    }
    let fraction = ((ms / 1_000) as f64 + (ms % 1_000) as f64 / 1_000.0) / 86_400.0;
    [day + fraction, day - 1.0 + fraction + 1.0]
        .iter()
        .any(|whole_ms| {
            [16, 15]
                .iter()
                .any(|digits| rounded_stored_serials(*whole_ms, *digits).contains(&serial))
        })
}

pub(crate) fn quantize(us: i64, column: &[Cell]) -> i64 {
    let milliseconds = column.iter().all(|cell| match cell {
        Cell::Timestamp(us) => written_as_stored_millisecond(to_serial(clamped(*us))),
        _ => true,
    });
    let units_per_day = if milliseconds { MS_PER_DAY } else { US_PER_DAY };
    from_serial(to_serial(clamped(us)), units_per_day)
}

fn clamped(us: i64) -> i64 {
    us.min(253_402_300_799_999_000)
}
