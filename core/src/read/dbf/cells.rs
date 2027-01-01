use arrow::array::{
    ArrayBuilder, BinaryBuilder, BooleanBuilder, Date32Builder, Float64Builder, Int64Builder,
    StringBuilder, TimestampMicrosecondBuilder,
};
use arrow::datatypes::{DataType, TimeUnit};
use chrono::NaiveDate;

pub(super) const MAX_EXACT_INTEGER_DIGITS: usize = 18;
const MAX_EXPONENT: usize = 308;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Kind {
    Text,
    Memo,
    Bytes,
    MemoBytes,
    Integer,
    DecimalText,
    Float,
    Logical,
    Date,
    DateTime,
    Int32,
    Double,
    Currency,
}

impl Kind {
    pub(super) fn data_type(self) -> DataType {
        match self {
            Kind::Text | Kind::Memo | Kind::DecimalText | Kind::Currency => DataType::Utf8,
            Kind::Bytes | Kind::MemoBytes => DataType::Binary,
            Kind::Integer | Kind::Int32 => DataType::Int64,
            Kind::Float | Kind::Double => DataType::Float64,
            Kind::Logical => DataType::Boolean,
            Kind::Date => DataType::Date32,
            Kind::DateTime => DataType::Timestamp(TimeUnit::Microsecond, None),
        }
    }
}

pub(super) enum Cell {
    Null,
    Text(String),
    Bytes(Vec<u8>),
    Int(i64),
    Float(f64),
    Bool(bool),
    Date(i32),
    Stamp(i64),
}

pub(super) enum Column {
    Text(StringBuilder),
    Bytes(BinaryBuilder),
    Int(Int64Builder),
    Float(Float64Builder),
    Bool(BooleanBuilder),
    Date(Date32Builder),
    Stamp(TimestampMicrosecondBuilder),
}

impl Column {
    pub(super) fn new(kind: Kind) -> Self {
        match kind.data_type() {
            DataType::Utf8 => Column::Text(StringBuilder::new()),
            DataType::Binary => Column::Bytes(BinaryBuilder::new()),
            DataType::Int64 => Column::Int(Int64Builder::new()),
            DataType::Float64 => Column::Float(Float64Builder::new()),
            DataType::Boolean => Column::Bool(BooleanBuilder::new()),
            DataType::Date32 => Column::Date(Date32Builder::new()),
            _ => Column::Stamp(TimestampMicrosecondBuilder::new()),
        }
    }

    pub(super) fn push(&mut self, cell: Cell) {
        match (self, cell) {
            (Column::Text(b), Cell::Null) => b.append_null(),
            (Column::Bytes(b), Cell::Null) => b.append_null(),
            (Column::Int(b), Cell::Null) => b.append_null(),
            (Column::Float(b), Cell::Null) => b.append_null(),
            (Column::Bool(b), Cell::Null) => b.append_null(),
            (Column::Date(b), Cell::Null) => b.append_null(),
            (Column::Stamp(b), Cell::Null) => b.append_null(),
            (Column::Text(b), Cell::Text(v)) => b.append_value(v),
            (Column::Bytes(b), Cell::Bytes(v)) => b.append_value(v),
            (Column::Int(b), Cell::Int(v)) => b.append_value(v),
            (Column::Float(b), Cell::Float(v)) => b.append_value(v),
            (Column::Bool(b), Cell::Bool(v)) => b.append_value(v),
            (Column::Date(b), Cell::Date(v)) => b.append_value(v),
            (Column::Stamp(b), Cell::Stamp(v)) => b.append_value(v),
            _ => unreachable!("a cell always matches its column's kind"),
        }
    }

    pub(super) fn finish(&mut self) -> arrow::array::ArrayRef {
        match self {
            Column::Text(b) => ArrayBuilder::finish(b),
            Column::Bytes(b) => ArrayBuilder::finish(b),
            Column::Int(b) => ArrayBuilder::finish(b),
            Column::Float(b) => ArrayBuilder::finish(b),
            Column::Bool(b) => ArrayBuilder::finish(b),
            Column::Date(b) => ArrayBuilder::finish(b),
            Column::Stamp(b) => ArrayBuilder::finish(b),
        }
    }
}

fn trim_number(bytes: &[u8]) -> &[u8] {
    let text = trim_text(bytes);
    let start = text.iter().position(|&b| b != b' ').unwrap_or(text.len());
    &text[start..]
}

pub(super) fn trim_text(bytes: &[u8]) -> &[u8] {
    let end = bytes
        .iter()
        .rposition(|&b| b != b' ' && b != 0)
        .map_or(0, |e| e + 1);
    &bytes[..end]
}

fn ascii(bytes: &[u8]) -> Option<&str> {
    bytes
        .is_ascii()
        .then(|| std::str::from_utf8(bytes).ok())
        .flatten()
}

fn shown(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).chars().take(32).collect()
}

pub(super) fn integer(bytes: &[u8]) -> Result<Cell, String> {
    let trimmed = trim_number(bytes);
    if trimmed.iter().all(|&b| b == b'*') {
        return Ok(Cell::Null);
    }
    ascii(trimmed)
        .and_then(|text| text.parse().ok().or_else(|| scientific_integer(text)))
        .map(Cell::Int)
        .ok_or_else(|| format!("'{}' is not a whole number", shown(trimmed)))
}

fn decimal_shape(text: &str) -> bool {
    let body = text.strip_prefix(['+', '-']).unwrap_or(text);
    let (whole, fraction) = body.split_once('.').unwrap_or((body, ""));
    let digits = |part: &str| part.bytes().all(|b| b.is_ascii_digit());
    digits(whole) && digits(fraction) && !(whole.is_empty() && fraction.is_empty())
}

fn scientific_text(text: &str) -> Option<String> {
    let (mantissa, exponent) = text.split_once(['e', 'E'])?;
    let exponent = exponent.parse::<i32>().ok()?;
    if exponent.unsigned_abs() as usize > MAX_EXPONENT || !decimal_shape(mantissa) {
        return None;
    }
    let sign = if mantissa.starts_with('-') { "-" } else { "" };
    let body = mantissa.trim_start_matches(['+', '-']);
    let (whole, fraction) = body.split_once('.').unwrap_or((body, ""));
    let point = whole.len() as i32 + exponent;
    let zeros = |count: i32| "0".repeat(usize::try_from(count).unwrap_or(0).min(MAX_EXPONENT));
    let before = zeros(-point);
    let after = zeros(point - (whole.len() + fraction.len()) as i32);
    let digits = format!("{before}{whole}{fraction}{after}");
    let (whole, fraction) = digits.split_at(usize::try_from(point).unwrap_or(0));
    let whole = match whole.trim_start_matches('0') {
        "" => "0",
        whole => whole,
    };
    let dot = if fraction.is_empty() { "" } else { "." };
    Some(format!("{sign}{whole}{dot}{fraction}"))
}

fn scientific_integer(text: &str) -> Option<i64> {
    let text = scientific_text(text)?;
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    fraction
        .bytes()
        .all(|b| b == b'0')
        .then(|| whole.parse().ok())
        .flatten()
}

pub(super) fn decimal_text(bytes: &[u8]) -> Result<Cell, String> {
    let trimmed = trim_number(bytes);
    if trimmed.iter().all(|&b| b == b'*') {
        return Ok(Cell::Null);
    }
    ascii(trimmed)
        .and_then(|text| {
            if decimal_shape(text) {
                Some(text.to_owned())
            } else {
                scientific_text(text)
            }
        })
        .map(Cell::Text)
        .ok_or_else(|| format!("'{}' is not a number", shown(trimmed)))
}

pub(super) fn float(bytes: &[u8]) -> Result<Cell, String> {
    let trimmed = trim_number(bytes);
    if trimmed.iter().all(|&b| b == b'*') {
        return Ok(Cell::Null);
    }
    ascii(trimmed)
        .filter(|text| {
            text.bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'+' | b'-' | b'e' | b'E'))
        })
        .and_then(|text| text.parse::<f64>().ok())
        .filter(|value| value.is_finite())
        .map(Cell::Float)
        .ok_or_else(|| format!("'{}' is not a number", shown(trimmed)))
}

pub(super) fn logical(bytes: &[u8]) -> Result<Cell, String> {
    match bytes.first() {
        Some(b'T' | b't' | b'Y' | b'y') => Ok(Cell::Bool(true)),
        Some(b'F' | b'f' | b'N' | b'n') => Ok(Cell::Bool(false)),
        Some(b'?' | b' ') | None => Ok(Cell::Null),
        Some(other) => Err(format!("'{}' is not a logical value", shown(&[*other]))),
    }
}

pub(super) fn date(bytes: &[u8]) -> Result<Cell, String> {
    let trimmed = trim_number(bytes);
    if trimmed.is_empty() || trimmed.iter().all(|&b| b == b'0') {
        return Ok(Cell::Null);
    }
    let bad = || format!("'{}' is not a YYYYMMDD date", shown(trimmed));
    let text = ascii(trimmed).filter(|t| t.len() == 8).ok_or_else(bad)?;
    let part = |range: std::ops::Range<usize>| text[range].parse::<u32>().ok();
    let (year, month, day) = (part(0..4), part(4..6), part(6..8));
    let parsed = year
        .zip(month)
        .zip(day)
        .and_then(|((y, m), d)| NaiveDate::from_ymd_opt(i32::try_from(y).ok()?, m, d))
        .ok_or_else(bad)?;
    Ok(Cell::Date(
        parsed
            .signed_duration_since(NaiveDate::default())
            .num_days() as i32,
    ))
}

const JULIAN_UNIX_EPOCH: i64 = 2_440_588;
const MILLIS_PER_DAY: i64 = 86_400_000;

pub(super) fn datetime(bytes: &[u8]) -> Result<Cell, String> {
    let day = i64::from(i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]));
    let millis = i64::from(i32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]));
    if day == 0 || bytes == b"        " {
        return Ok(Cell::Null);
    }
    if !(0..MILLIS_PER_DAY).contains(&millis) {
        return Err(format!("{millis} milliseconds is not a time of day"));
    }
    (day - JULIAN_UNIX_EPOCH)
        .checked_mul(MILLIS_PER_DAY)
        .and_then(|ms| ms.checked_add(millis))
        .and_then(|ms| ms.checked_mul(1000))
        .map(Cell::Stamp)
        .ok_or_else(|| format!("Julian day {day} is outside the supported range"))
}

pub(super) fn int32(bytes: &[u8]) -> Cell {
    Cell::Int(i64::from(i32::from_le_bytes([
        bytes[0], bytes[1], bytes[2], bytes[3],
    ])))
}

pub(super) fn double(bytes: &[u8]) -> Cell {
    let mut raw = [0u8; 8];
    raw.copy_from_slice(&bytes[..8]);
    Cell::Float(f64::from_le_bytes(raw))
}

pub(super) fn currency(bytes: &[u8]) -> Cell {
    let mut raw = [0u8; 8];
    raw.copy_from_slice(&bytes[..8]);
    let value = i64::from_le_bytes(raw);
    let magnitude = value.unsigned_abs();
    Cell::Text(format!(
        "{}{}.{:04}",
        if value < 0 { "-" } else { "" },
        magnitude / 10_000,
        magnitude % 10_000
    ))
}
