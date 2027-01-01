use super::input::Fault;
use crate::read::json::tree::{first_duplicate, Json, Record};

pub(super) fn float(value: f64) -> Result<Json, Fault> {
    if value.is_finite() {
        Ok(Json::Num(format!("{value:?}").into()))
    } else {
        Err(Fault::bad(
            "a float is NaN or infinite, which has no JSON value",
        ))
    }
}

pub(super) fn unsigned(value: u64) -> Json {
    match i64::try_from(value) {
        Ok(value) => Json::Int(value),
        Err(_) => Json::Num(value.to_string().into()),
    }
}

pub(super) fn text(bytes: Vec<u8>) -> Result<String, Fault> {
    String::from_utf8(bytes).map_err(|_| Fault::bad("a string is not valid UTF-8"))
}

pub(super) fn unique(entries: Record) -> Result<Record, Fault> {
    match first_duplicate(&entries) {
        Some(key) => Err(Fault::bad(format!(
            "the key '{key}' appears twice in one map"
        ))),
        None => Ok(entries),
    }
}

pub(super) fn micros(seconds: i64, nanos: u32) -> Result<i64, Fault> {
    seconds
        .checked_mul(1_000_000)
        .and_then(|micros| micros.checked_add(i64::from(nanos / 1_000)))
        .ok_or_else(|| Fault::bad("a timestamp is outside the range of microsecond timestamps"))
}

pub(super) fn key(value: Json) -> Result<String, Fault> {
    match value {
        Json::Str(key) => Ok(key),
        _ => Err(Fault::bad("a map key is not a string")),
    }
}
