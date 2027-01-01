use crate::IqlebError;
use std::path::Path;

thread_local! {
    static REFUSAL: std::cell::RefCell<Option<Refusal>> = const { std::cell::RefCell::new(None) };
}

struct Refusal {
    column: Option<String>,
    datatype: &'static str,
    value: String,
}

pub(super) fn refuse(datatype: &'static str, value: impl ToString) -> String {
    let value = value.to_string();
    let message = format!("{datatype} value {value} is outside Iqleb's supported calendar range");
    REFUSAL.with(|slot| {
        *slot.borrow_mut() = Some(Refusal {
            column: None,
            datatype,
            value,
        });
    });
    message
}

pub(super) fn tag_refusal_column(column: &str) {
    REFUSAL.with(|slot| {
        if let Some(refusal) = slot.borrow_mut().as_mut() {
            refusal.column.get_or_insert_with(|| column.to_string());
        }
    });
}

pub(super) fn take_refusal(path: &Path) -> Option<IqlebError> {
    REFUSAL
        .with(|slot| slot.borrow_mut().take())
        .map(|refusal| IqlebError::TemporalOutOfRange {
            path: path.display().to_string(),
            column: refusal.column.unwrap_or_default(),
            datatype: refusal.datatype,
            value: refusal.value,
        })
}

pub(super) fn format_time(value: i64, per_second: i64) -> Result<String, String> {
    if value < 0 || value >= 86_400 * per_second {
        let datatype = if per_second == 1_000 {
            "Time32(Millisecond)"
        } else {
            "Time64(Microsecond)"
        };
        return Err(refuse(datatype, value));
    }
    let nanos = (value % per_second) * (1_000_000_000 / per_second);
    chrono::NaiveTime::from_num_seconds_from_midnight_opt((value / per_second) as u32, nanos as u32)
        .map(|time| time.format("%H:%M:%S%.f").to_string())
        .ok_or_else(|| refuse("Time", value))
}

pub(super) fn format_date(days: i32) -> Result<String, String> {
    let epoch = chrono::NaiveDate::from_ymd_opt(1970, 1, 1).expect("valid epoch");
    epoch
        .checked_add_signed(chrono::Duration::days(i64::from(days)))
        .filter(|date| (1..=9999).contains(&chrono::Datelike::year(date)))
        .map(|date| date.to_string())
        .ok_or_else(|| refuse("Date32", days))
}

pub(super) fn format_timestamp(micros: i64) -> Result<String, String> {
    chrono::DateTime::from_timestamp_micros(micros)
        .map(|value| value.naive_utc())
        .filter(|value| (1..=9999).contains(&chrono::Datelike::year(value)))
        .map(|value| value.format("%Y-%m-%dT%H:%M:%S%.f").to_string())
        .ok_or_else(|| refuse("Timestamp(Microsecond)", micros))
}

pub(super) fn ensure_value_depth(depth: u32) -> Result<(), String> {
    if depth >= crate::nested::MAX_NESTED_DEPTH {
        Err(format!(
            "Avro value nests past {} levels",
            crate::nested::MAX_NESTED_DEPTH
        ))
    } else {
        Ok(())
    }
}
