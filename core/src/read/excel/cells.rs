// Excel cell extraction and type mapping.

use arrow::array::{
    ArrayRef, BooleanBuilder, Date32Builder, Float64Builder, Int64Builder, RecordBatch,
    StringBuilder, TimestampMicrosecondBuilder,
};
use arrow::datatypes::SchemaRef;
use calamine::{Data, ExcelDateTime, ExcelDateTimeType};
use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, Timelike, Utc};
use std::path::Path;
use std::sync::Arc;

use crate::note::{column_changes_note, ChangeClass, ColumnChange, NoteDetail, NoteKind};
use crate::types::{ColKind, UiType};
use crate::{Detail, IqlebError, Note, Ours};

const MAX_PREALLOCATED_ROWS: usize = 64 * 1024;

const UNIX_EPOCH_DATE: NaiveDate = match NaiveDate::from_ymd_opt(1970, 1, 1) {
    Some(d) => d,
    None => unreachable!(),
};

const US_PER_DAY: i64 = 86_400_000_000;

const FIRST_1904_SERIAL_WITHOUT_LEAP_DAY_SKIP: f64 = -1402.0;

const EXCEL_SERIAL_RANGE: std::ops::Range<f64> = -693_593.0..2_958_466.0;

const EXCEL_DURATION_SERIAL_RANGE: std::ops::Range<f64> = -693_594.0..2_958_466.0;

const EXCEL_SERIAL_RANGE_1904: std::ops::Range<f64> = -695_055.0..2_957_004.0;

fn is_1904_datetime(edt: &ExcelDateTime) -> bool {
    edt.is_datetime()
        && ExcelDateTime::new(edt.as_f64(), ExcelDateTimeType::DateTime, false) != *edt
}

fn serial_in_range(edt: &ExcelDateTime) -> bool {
    let range = if is_1904_datetime(edt) {
        EXCEL_SERIAL_RANGE_1904
    } else if edt.is_datetime() {
        EXCEL_SERIAL_RANGE
    } else {
        EXCEL_DURATION_SERIAL_RANGE
    };
    range.contains(&edt.as_f64())
}

pub(super) fn is_out_of_range_serial(cell: &Data) -> bool {
    matches!(cell, Data::DateTime(edt) if !serial_in_range(edt))
}

fn has_fraction_digits_beyond(s: &str, kept: usize) -> bool {
    s.split_once('.').is_some_and(|(_, fraction)| {
        fraction
            .bytes()
            .take_while(u8::is_ascii_digit)
            .skip(kept)
            .any(|digit| digit != b'0')
    })
}

pub(super) fn drops_fraction_digits(cell: &Data) -> bool {
    matches!(cell, Data::DateTimeIso(s) if has_fraction_digits_beyond(s, 6) && iso_datetime(s).is_some())
}

pub(super) fn truncated_fractions_note(
    headers: &[String],
    counts: &[u64],
    ui_types: &[UiType],
) -> Option<Note> {
    column_changes_note(
        headers
            .iter()
            .zip(counts)
            .zip(ui_types)
            .filter(|((_, count), ui)| **count > 0 && **ui == UiType::Timestamp)
            .map(|((name, count), _)| {
                let cells = if *count == 1 { "cell" } else { "cells" };
                ColumnChange::new(
                    name,
                    ChangeClass::Value,
                    format!("ns -> us (truncated; {count} {cells})"),
                )
            })
            .collect(),
    )
}

pub(super) fn out_of_range_serials_note(headers: &[String], counts: &[u64]) -> Option<Note> {
    let affected: Vec<(&String, u64)> = headers
        .iter()
        .zip(counts)
        .filter(|(_, count)| **count > 0)
        .map(|(name, count)| (name, *count))
        .collect();
    let mut note = column_changes_note(
        affected
            .iter()
            .map(|(name, count)| {
                ColumnChange::new(
                    *name,
                    ChangeClass::Type,
                    format!(
                        "-> text ({} outside the Excel date range kept as serial numbers)",
                        crate::read::dimensions::counted(*count, "date cell")
                    ),
                )
            })
            .collect(),
    )?;
    let mut details = affected.into_iter().map(|(name, count)| NoteDetail {
        columns: vec![name.clone()],
        count: Some(count),
        ..NoteDetail::new(NoteKind::SerialDatesKept)
    });
    note.detail = details.next()?;
    note.more = details.collect();
    Some(note)
}

pub(super) fn kind_of(cell: &Data) -> ColKind {
    match cell {
        Data::Empty | Data::Error(_) => ColKind::Unknown,
        Data::Int(_) => ColKind::Integer,
        Data::Float(f) => {
            if f.fract() == 0.0 && f.is_finite() && (i64::MIN as f64..2f64.powi(63)).contains(f) {
                ColKind::Integer
            } else {
                ColKind::Float
            }
        }
        Data::Bool(_) => ColKind::Boolean,
        Data::String(s) => {
            if s.trim().is_empty() {
                ColKind::Unknown
            } else {
                ColKind::Str
            }
        }
        _ if time_only(cell).is_some() => ColKind::Str,
        Data::DateTime(edt) => match precise_datetime(edt, false) {
            Some(dt) if edt.is_datetime() => {
                if dt.time() == NaiveTime::MIN {
                    ColKind::Date
                } else {
                    ColKind::Timestamp
                }
            }
            _ => ColKind::Str,
        },
        Data::DateTimeIso(s) if iso_is_midnight(s) => ColKind::Date,
        Data::DateTimeIso(_) => ColKind::Timestamp,
        Data::DurationIso(_) => ColKind::Str,
    }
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

const FIRST_COARSE_SERIAL: f64 = 65_536.0;

fn is_a_whole_millisecond_to_the_stored_double(edt: &ExcelDateTime, day: f64, ms: i64) -> bool {
    let serial = edt.as_f64();
    if serial.abs() < FIRST_COARSE_SERIAL {
        return ((serial - day) * US_PER_DAY as f64).round() as i64 % 1_000 == 0;
    }
    let whole_ms = day + ms as f64 / 86_400_000.0;
    let spacing = f64::from_bits(serial.abs().to_bits() + 1) - serial.abs();
    let snapped = ExcelDateTime::new(whole_ms, ExcelDateTimeType::DateTime, is_1904_datetime(edt));
    serial_in_range(&snapped) && (serial - whole_ms).abs() <= spacing
}

pub(super) fn fits_a_millisecond_column(cell: &Data) -> bool {
    match cell {
        Data::DateTime(edt) if edt.is_datetime() => {
            let serial = edt.as_f64();
            let day = serial.floor();
            let ms = ((serial - day) * 86_400_000.0).round() as i64;
            if is_a_whole_millisecond_to_the_stored_double(edt, day, ms) {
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
        _ => true,
    }
}

pub(crate) fn serial_fits_a_millisecond_column(serial: f64) -> bool {
    fits_a_millisecond_column(&Data::DateTime(ExcelDateTime::new(
        serial,
        ExcelDateTimeType::DateTime,
        false,
    )))
}

pub(super) fn precise_datetime(edt: &ExcelDateTime, milliseconds: bool) -> Option<NaiveDateTime> {
    if !serial_in_range(edt) {
        return None;
    }
    let as_1900 = ExcelDateTime::new(edt.as_f64(), ExcelDateTimeType::DateTime, false);
    let anchor = if edt.is_datetime() && (0.0..1.0).contains(&edt.as_f64()) {
        as_1900.as_datetime()?
    } else {
        let anchor = edt.as_datetime()?;
        let first_unskipped = if anchor == as_1900.as_datetime()? {
            0.0
        } else {
            FIRST_1904_SERIAL_WITHOUT_LEAP_DAY_SKIP
        };
        if edt.as_f64() < first_unskipped {
            anchor - TimeDelta::days(1)
        } else {
            anchor
        }
    };
    if !edt.is_datetime() {
        return Some(anchor);
    }

    let serial = edt.as_f64();
    let fraction = serial - serial.floor();
    let exact_us_of_day = if milliseconds {
        (fraction * 86_400_000.0).round() as i64 * 1_000
    } else {
        (fraction * US_PER_DAY as f64).round() as i64
    };

    let anchor_us_of_day = anchor
        .signed_duration_since(anchor.date().and_time(chrono::NaiveTime::MIN))
        .num_microseconds()?;

    let mut delta = exact_us_of_day - anchor_us_of_day;
    if delta > US_PER_DAY / 2 {
        delta -= US_PER_DAY;
    } else if delta < -US_PER_DAY / 2 {
        delta += US_PER_DAY;
    }

    anchor.checked_add_signed(TimeDelta::microseconds(delta))
}

pub(super) fn cell_datetime(
    cell: &Data,
    milliseconds: bool,
) -> Result<Option<NaiveDateTime>, IqlebError> {
    match cell {
        Data::DateTime(edt) if edt.is_datetime() => Ok(precise_datetime(edt, milliseconds)),
        Data::DateTimeIso(s) => parse_iso_datetime(s),
        _ => Ok(None),
    }
}

fn serial_time(edt: &ExcelDateTime, milliseconds: bool) -> Option<NaiveTime> {
    if !edt.is_datetime() || !(0.0..1.0).contains(&edt.as_f64()) {
        return None;
    }
    precise_datetime(edt, milliseconds).map(|dt| dt.time())
}

fn rounds_to_serial_zero(edt: &ExcelDateTime) -> bool {
    (edt.as_f64() * US_PER_DAY as f64).round() == 0.0
}

fn time_only(cell: &Data) -> Option<NaiveTime> {
    match cell {
        Data::DateTime(edt) if !rounds_to_serial_zero(edt) => serial_time(edt, false),
        Data::DateTimeIso(s) => iso_time_only(s),
        Data::DurationIso(s) => iso_duration_time(s),
        _ => None,
    }
}

#[derive(Clone, Copy)]
pub(super) struct TemporalColumn {
    milliseconds: bool,
    has_time_only: bool,
    has_long_duration: bool,
}

impl TemporalColumn {
    pub(super) fn new() -> Self {
        Self {
            milliseconds: true,
            has_time_only: false,
            has_long_duration: false,
        }
    }

    pub(super) fn of(cells: &[Data]) -> Self {
        let mut column = Self::new();
        cells.iter().for_each(|cell| column.observe(cell));
        column
    }

    pub(super) fn observe(&mut self, cell: &Data) {
        let is_time_only = time_only(cell).is_some();
        self.milliseconds = self.milliseconds && fits_a_millisecond_column(cell);
        self.has_time_only |=
            is_time_only || matches!(cell, Data::DateTime(edt) if !edt.is_datetime());
        self.has_long_duration |= matches!(cell, Data::DurationIso(_)) && !is_time_only;
    }
}

fn strip_iso_zone(s: &str) -> Option<&str> {
    if let Some(rest) = s.strip_suffix('Z') {
        return Some(rest);
    }
    let (rest, offset) = s.split_at_checked(s.len().checked_sub(6)?)?;
    let offset = offset.strip_prefix(['+', '-'])?;
    NaiveTime::parse_from_str(offset, "%H:%M")
        .is_ok()
        .then_some(rest)
}

fn iso_time_only(s: &str) -> Option<NaiveTime> {
    let time = strip_iso_zone(s).unwrap_or(s);
    if time.as_bytes().get(2) != Some(&b':') {
        return None;
    }
    NaiveTime::parse_from_str(time, "%H:%M:%S%.f")
        .or_else(|_| NaiveTime::parse_from_str(time, "%H:%M"))
        .ok()
        .filter(|time| !is_leap_second(*time))
}

fn iso_zoned_date(s: &str) -> Option<NaiveDateTime> {
    NaiveDate::parse_from_str(strip_iso_zone(s)?, "%Y-%m-%d")
        .ok()?
        .and_hms_opt(0, 0, 0)
}

fn is_leap_second(time: NaiveTime) -> bool {
    time.nanosecond() >= 1_000_000_000
}

fn iso_datetime(s: &str) -> Option<NaiveDateTime> {
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return (!is_leap_second(dt.time())).then(|| dt.with_timezone(&Utc).naive_utc());
    }
    if let Ok(dt) = NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%.f") {
        return (!is_leap_second(dt.time())).then_some(dt);
    }
    if let Some(d) = NaiveDate::parse_from_str(s, "%Y-%m-%d")
        .ok()
        .and_then(|d| d.and_hms_opt(0, 0, 0))
    {
        return Some(d);
    }
    iso_zoned_date(s)
}

fn iso_is_midnight(s: &str) -> bool {
    match DateTime::parse_from_rfc3339(s) {
        Ok(dt) => dt.time() == NaiveTime::MIN && dt.naive_utc().time() == NaiveTime::MIN,
        Err(_) => iso_datetime(s).is_some_and(|dt| dt.time() == NaiveTime::MIN),
    }
}

fn iso_duration_time(s: &str) -> Option<NaiveTime> {
    let mut rest = s.strip_prefix("PT")?;
    let mut nanos = 0i64;
    let mut last_rank = 0;
    while !rest.is_empty() {
        let end = rest.find(|c: char| !(c.is_ascii_digit() || c == '.'))?;
        let (number, tail) = rest.split_at(end);
        let (rank, unit_nanos) = match tail.chars().next()? {
            'H' => (1, 3_600_000_000_000.0),
            'M' => (2, 60_000_000_000.0),
            'S' => (3, 1_000_000_000.0),
            _ => return None,
        };
        if rank <= last_rank {
            return None;
        }
        last_rank = rank;
        nanos = nanos.saturating_add((number.parse::<f64>().ok()? * unit_nanos).round() as i64);
        rest = &tail[1..];
    }
    if last_rank == 0 || nanos >= US_PER_DAY * 1_000 {
        return None;
    }
    NaiveTime::from_num_seconds_from_midnight_opt(
        (nanos / 1_000_000_000) as u32,
        (nanos % 1_000_000_000) as u32,
    )
}

fn parse_iso_datetime(s: &str) -> Result<Option<NaiveDateTime>, IqlebError> {
    if s.is_empty() {
        return Ok(None);
    }
    iso_datetime(s)
        .map(Some)
        .ok_or_else(|| IqlebError::ReadFailed {
            path: String::new(),
            detail: Detail::ours(Ours::ExcelDateTimeUnparseable {
                value: s.to_string(),
            }),
        })
}

fn time_text(time: NaiveTime) -> String {
    time.format("%H:%M:%S%.f").to_string()
}

fn datetime_text(dt: NaiveDateTime) -> String {
    if dt.time() == NaiveTime::MIN {
        dt.date().to_string()
    } else {
        dt.format("%Y-%m-%dT%H:%M:%S%.f").to_string()
    }
}

pub(super) fn with_workbook_path(error: IqlebError, path: &Path) -> IqlebError {
    let named = match error {
        IqlebError::ReadFailed {
            path: error_path,
            detail,
        } if error_path.is_empty() => IqlebError::ReadFailed {
            path: path.display().to_string(),
            detail,
        },
        other => other,
    };
    super::damaged::in_our_words(path, named)
}

pub(super) fn cell_to_string(cell: &Data, column: TemporalColumn) -> Option<String> {
    match cell {
        Data::Empty | Data::Error(_) => None,
        Data::String(s) => (!s.is_empty()).then(|| s.clone()),
        Data::Int(i) => Some(i.to_string()),
        Data::Float(f) => Some(format!("{f}")),
        Data::Bool(b) => Some(b.to_string()),
        Data::DateTime(edt) => {
            if !serial_in_range(edt) {
                Some(format!("{}", edt.as_f64()))
            } else if edt.is_datetime() {
                let time = serial_time(edt, column.milliseconds).filter(|_| column.has_time_only);
                time.map(time_text)
                    .or_else(|| precise_datetime(edt, column.milliseconds).map(datetime_text))
            } else {
                let total_ms = (edt.as_f64() * 86_400_000.0).round() as i64;
                let sign = if total_ms < 0 { "-" } else { "" };
                let ms = total_ms.unsigned_abs();
                let fraction = match ms % 1000 {
                    0 => String::new(),
                    sub => format!(".{sub:03}"),
                };
                let seconds = ms / 1000;
                Some(format!(
                    "{sign}{:02}:{:02}:{:02}{fraction}",
                    seconds / 3600,
                    (seconds % 3600) / 60,
                    seconds % 60
                ))
            }
        }
        Data::DateTimeIso(s) if has_fraction_digits_beyond(s, 9) => Some(s.clone()),
        Data::DateTimeIso(s) => Some(match (iso_time_only(s), iso_datetime(s)) {
            (Some(time), _) => time_text(time),
            (None, Some(dt)) if column.has_time_only || iso_is_midnight(s) => datetime_text(dt),
            _ => s.clone(),
        }),
        Data::DurationIso(s) => Some(
            iso_duration_time(s)
                .filter(|_| !column.has_long_duration && !has_fraction_digits_beyond(s, 9))
                .map_or_else(|| s.clone(), time_text),
        ),
    }
}

static EMPTY_CELL: Data = Data::Empty;

pub(super) fn cell_at(row: &[Data], col: usize) -> &Data {
    row.get(col).unwrap_or(&EMPTY_CELL)
}

pub(super) fn build_batch(
    schema: &SchemaRef,
    ui_types: &[UiType],
    temporal_columns: &[TemporalColumn],
    rows: &[&[Data]],
) -> Result<RecordBatch, IqlebError> {
    let mut columns: Vec<ArrayRef> = Vec::with_capacity(ui_types.len().min(MAX_PREALLOCATED_ROWS));
    for (col, ui) in ui_types.iter().enumerate() {
        let temporal = temporal_columns[col];
        let column: ArrayRef = match ui {
            UiType::Integer => {
                let mut b = Int64Builder::with_capacity(rows.len().min(MAX_PREALLOCATED_ROWS));
                for row in rows {
                    match cell_at(row, col) {
                        Data::Int(i) => b.append_value(*i),
                        Data::Float(f) => b.append_value(*f as i64),
                        _ => b.append_null(),
                    }
                }
                Arc::new(b.finish())
            }
            UiType::Float => {
                let mut b = Float64Builder::with_capacity(rows.len().min(MAX_PREALLOCATED_ROWS));
                for row in rows {
                    match cell_at(row, col) {
                        Data::Int(i) => b.append_value(*i as f64),
                        Data::Float(f) => b.append_value(*f),
                        _ => b.append_null(),
                    }
                }
                Arc::new(b.finish())
            }
            UiType::Boolean => {
                let mut b = BooleanBuilder::with_capacity(rows.len().min(MAX_PREALLOCATED_ROWS));
                for row in rows {
                    match cell_at(row, col) {
                        Data::Bool(v) => b.append_value(*v),
                        _ => b.append_null(),
                    }
                }
                Arc::new(b.finish())
            }
            UiType::Date => {
                let mut b = Date32Builder::with_capacity(rows.len().min(MAX_PREALLOCATED_ROWS));
                for row in rows {
                    match cell_datetime(cell_at(row, col), temporal.milliseconds)? {
                        Some(dt) => b.append_value((dt.date() - UNIX_EPOCH_DATE).num_days() as i32),
                        None => b.append_null(),
                    }
                }
                Arc::new(b.finish())
            }
            UiType::Timestamp => {
                let mut b = TimestampMicrosecondBuilder::with_capacity(
                    rows.len().min(MAX_PREALLOCATED_ROWS),
                );
                for row in rows {
                    match cell_datetime(cell_at(row, col), temporal.milliseconds)? {
                        Some(dt) => b.append_value(dt.and_utc().timestamp_micros()),
                        None => b.append_null(),
                    }
                }
                Arc::new(b.finish())
            }
            UiType::String | UiType::Nested | UiType::Binary => {
                let mut b =
                    StringBuilder::with_capacity(rows.len().min(MAX_PREALLOCATED_ROWS), rows.len());
                for row in rows {
                    b.append_option(cell_to_string(cell_at(row, col), temporal));
                }
                Arc::new(b.finish())
            }
        };
        columns.push(column);
    }
    RecordBatch::try_new(schema.clone(), columns).map_err(|e| IqlebError::ReadFailed {
        path: String::new(),
        detail: Detail::foreign(e),
    })
}

#[cfg(test)]
mod tests;
