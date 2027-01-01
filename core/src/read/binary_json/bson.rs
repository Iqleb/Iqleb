use std::io::Read;

use super::input::{Fault, Input, MAX_DECODE_DEPTH, MAX_RECORD_VALUES};
use super::values::{float, text, unique};
use super::Records;
use crate::read::json::tree::{Json, Record};

pub(super) struct Bson<R> {
    input: Input<R>,
}

impl<R: Read> Bson<R> {
    pub(super) fn new(input: Input<R>) -> Self {
        Self { input }
    }
}

impl<R: Read + Send> Records for Bson<R> {
    fn offset(&self) -> u64 {
        self.input.offset()
    }

    fn next(&mut self) -> Result<Option<Record>, Fault> {
        if self.input.peek()?.is_none() {
            return Ok(None);
        }
        self.input.begin_record();
        let length = u64::from(u32::from_le_bytes(self.input.take_array()?));
        if length < 5 {
            return Err(Fault::bad(format!(
                "a document declares a length of {length} bytes, below the minimum of 5"
            )));
        }
        let body = self.input.take(length - 4)?;
        let whole = [(length as u32).to_le_bytes().as_slice(), body.as_slice()].concat();
        let mut parser = Parser {
            bytes: &whole,
            at: 0,
            values_left: MAX_RECORD_VALUES,
        };
        parser.document(1).map(Some)
    }
}

struct Parser<'a> {
    bytes: &'a [u8],
    at: usize,
    values_left: u32,
}

impl Parser<'_> {
    fn take(&mut self, count: usize) -> Result<&[u8], Fault> {
        let end = self
            .at
            .checked_add(count)
            .filter(|end| *end <= self.bytes.len())
            .ok_or_else(|| Fault::bad("a value runs past the end of its document"))?;
        let slice = &self.bytes[self.at..end];
        self.at = end;
        Ok(slice)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], Fault> {
        Ok(self.take(N)?.try_into().expect("N bytes"))
    }

    fn cstring(&mut self) -> Result<String, Fault> {
        let rest = &self.bytes[self.at..];
        let length = rest
            .iter()
            .position(|byte| *byte == 0)
            .ok_or_else(|| Fault::bad("an element name is not terminated"))?;
        let name = text(rest[..length].to_vec())?;
        self.at += length + 1;
        Ok(name)
    }

    fn string(&mut self) -> Result<String, Fault> {
        let length = i32::from_le_bytes(self.array()?);
        let length = usize::try_from(length)
            .ok()
            .filter(|length| *length >= 1)
            .ok_or_else(|| Fault::bad("a string declares an invalid length"))?;
        let mut bytes = self.take(length)?.to_vec();
        if bytes.pop() != Some(0) {
            return Err(Fault::bad("a string is not terminated"));
        }
        text(bytes)
    }

    fn document(&mut self, depth: u32) -> Result<Record, Fault> {
        if depth > MAX_DECODE_DEPTH {
            return Err(Fault::bad("values nest deeper than the supported depth"));
        }
        let start = self.at;
        let length = i32::from_le_bytes(self.array()?);
        let length = usize::try_from(length)
            .ok()
            .filter(|length| *length >= 5)
            .ok_or_else(|| Fault::bad("a document declares an invalid length"))?;
        let end = start
            .checked_add(length)
            .filter(|end| *end <= self.bytes.len())
            .ok_or_else(|| Fault::bad("a nested document runs past the end of its parent"))?;
        let mut entries = Vec::new();
        loop {
            let kind = self.array::<1>()?[0];
            if kind == 0 {
                break;
            }
            self.values_left = self.values_left.checked_sub(1).ok_or_else(|| {
                Fault::bad(format!(
                    "a record holds more than {MAX_RECORD_VALUES} values"
                ))
            })?;
            let name = self.cstring()?;
            let value = self.value(kind, depth)?;
            entries.push((name, value));
        }
        if self.at != end {
            return Err(Fault::bad("a document's length disagrees with its content"));
        }
        unique(entries)
    }

    fn value(&mut self, kind: u8, depth: u32) -> Result<Json, Fault> {
        Ok(match kind {
            0x01 => float(f64::from_le_bytes(self.array()?))?,
            0x02 => Json::Str(self.string()?),
            0x03 => Json::Object(self.document(depth + 1)?),
            0x04 => Json::Array(
                self.document(depth + 1)?
                    .into_iter()
                    .map(|(_, value)| value)
                    .collect(),
            ),
            0x05 => {
                let length = i32::from_le_bytes(self.array()?);
                let length = usize::try_from(length)
                    .map_err(|_| Fault::bad("a binary value declares a negative length"))?;
                let subtype = self.array::<1>()?[0];
                let bytes = self.take(length)?;
                let payload = if subtype == 2 {
                    let invalid = || Fault::bad("a BSON binary value has an invalid inner length");
                    let (inner, data) = bytes.split_first_chunk::<4>().ok_or_else(invalid)?;
                    if usize::try_from(i32::from_le_bytes(*inner)).ok() != Some(data.len()) {
                        return Err(invalid());
                    }
                    data
                } else {
                    bytes
                };
                Json::Bytes(payload.to_vec())
            }
            0x07 => Json::Str(self.take(12)?.iter().map(|b| format!("{b:02x}")).collect()),
            0x08 => match self.array::<1>()?[0] {
                0 => Json::Bool(false),
                1 => Json::Bool(true),
                _ => return Err(Fault::bad("a boolean is neither 0 nor 1")),
            },
            0x09 => {
                let millis = i64::from_le_bytes(self.array()?);
                Json::Timestamp(
                    millis
                        .checked_mul(1_000)
                        .ok_or_else(|| Fault::bad("a datetime is outside the supported range"))?,
                )
            }
            0x0a => Json::Null,
            0x10 => Json::Int(i64::from(i32::from_le_bytes(self.array()?))),
            0x12 => Json::Int(i64::from_le_bytes(self.array()?)),
            0x13 => Json::Str(decimal128(u128::from_le_bytes(self.array()?))),
            other => {
                return Err(Fault::bad(format!(
                    "element type 0x{other:02x} is not supported"
                )))
            }
        })
    }
}

fn decimal128(bits: u128) -> String {
    let negative = bits >> 127 == 1;
    let sign = if negative { "-" } else { "" };
    match (bits >> 122) & 0x1f {
        0x1f => return "NaN".to_string(),
        0x1e => return format!("{sign}Infinity"),
        _ => {}
    }
    let (exponent, coefficient) = if (bits >> 125) & 0x3 == 0x3 {
        (((bits >> 111) & 0x3fff) as i32, 0u128)
    } else {
        (((bits >> 113) & 0x3fff) as i32, bits & ((1u128 << 113) - 1))
    };
    let coefficient = if coefficient > 9_999_999_999_999_999_999_999_999_999_999_999 {
        0
    } else {
        coefficient
    };
    let exponent = exponent - 6176;
    let digits = coefficient.to_string();
    let adjusted = exponent + digits.len() as i32 - 1;
    let body = if exponent == 0 {
        digits
    } else if exponent < 0 && adjusted >= -6 {
        let point = digits.len() as i32 + exponent;
        if point > 0 {
            format!(
                "{}.{}",
                &digits[..point as usize],
                &digits[point as usize..]
            )
        } else {
            format!(
                "0.{digits:0>width$}",
                width = exponent.unsigned_abs() as usize
            )
        }
    } else {
        let mantissa = if digits.len() > 1 {
            format!("{}.{}", &digits[..1], &digits[1..])
        } else {
            digits
        };
        format!("{mantissa}E{adjusted:+}")
    };
    format!("{sign}{body}")
}
