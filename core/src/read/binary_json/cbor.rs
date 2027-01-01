use std::io::Read;

use super::input::{Fault, Input, MAX_DECODE_DEPTH};
use super::values::{float, key, micros, text, unique, unsigned};
use super::Records;
use crate::read::json::tree::{Json, Record};

const BREAK: u8 = 0xff;
const SELF_DESCRIBE: u64 = 55_799;

enum Mode {
    Start,
    Array(Option<u64>),
    Stream,
    Done,
}

enum Head {
    Count(u64),
    Indefinite,
}

pub(super) struct Cbor<R> {
    input: Input<R>,
    mode: Mode,
}

impl<R: Read> Cbor<R> {
    pub(super) fn new(input: Input<R>) -> Self {
        Self {
            input,
            mode: Mode::Start,
        }
    }

    fn argument(&mut self, info: u8) -> Result<Head, Fault> {
        Ok(Head::Count(match info {
            0..=23 => u64::from(info),
            24 => u64::from(self.input.byte()?),
            25 => u64::from(u16::from_be_bytes(self.input.take_array()?)),
            26 => u64::from(u32::from_be_bytes(self.input.take_array()?)),
            27 => u64::from_be_bytes(self.input.take_array()?),
            31 => return Ok(Head::Indefinite),
            _ => return Err(Fault::bad("an additional-information value is reserved")),
        }))
    }

    fn skip_self_describe(&mut self) -> Result<(), Fault> {
        if self.input.peek()? == Some(0xd9) {
            let [_, high, low] = self.input.take_array()?;
            let tag = u16::from_be_bytes([high, low]);
            if u64::from(tag) != SELF_DESCRIBE {
                return Err(Fault::bad(format!("tag {tag} is not supported")));
            }
        }
        Ok(())
    }

    fn start(&mut self) -> Result<(), Fault> {
        self.skip_self_describe()?;
        self.mode = match self.input.peek()? {
            None => Mode::Done,
            Some(first) if first >> 5 == 4 => {
                self.input.byte()?;
                match self.argument(first & 0x1f)? {
                    Head::Count(count) if count > self.input.remaining() => {
                        return Err(Fault::bad(format!(
                            "the array declares {count} elements but the file is shorter"
                        )))
                    }
                    Head::Count(count) => Mode::Array(Some(count)),
                    Head::Indefinite => Mode::Array(None),
                }
            }
            Some(first) if first >> 5 == 5 => Mode::Stream,
            Some(_) => {
                return Err(Fault::bad(
                    "expected an array of maps or a stream of maps at the start of the file",
                ))
            }
        };
        Ok(())
    }

    fn record(&mut self) -> Result<Record, Fault> {
        self.input.begin_record();
        let first = self.input.byte()?;
        if first >> 5 != 5 {
            return Err(Fault::bad("a record is not a map"));
        }
        let head = self.argument(first & 0x1f)?;
        self.map(head, 1)
    }

    fn map(&mut self, head: Head, depth: u32) -> Result<Record, Fault> {
        if depth > MAX_DECODE_DEPTH {
            return Err(Fault::bad("values nest deeper than the supported depth"));
        }
        let mut entries = Vec::new();
        match head {
            Head::Count(count) => {
                if count.saturating_mul(2) > self.input.remaining() {
                    return Err(Fault::bad(format!(
                        "a map declares {count} entries but the file is shorter"
                    )));
                }
                for _ in 0..count {
                    let name = key(self.value(depth)?)?;
                    entries.push((name, self.value(depth)?));
                }
            }
            Head::Indefinite => {
                while self.input.peek()? != Some(BREAK) {
                    let name = key(self.value(depth)?)?;
                    entries.push((name, self.value(depth)?));
                }
                self.input.byte()?;
            }
        }
        unique(entries)
    }

    fn array(&mut self, head: Head, depth: u32) -> Result<Json, Fault> {
        if depth > MAX_DECODE_DEPTH {
            return Err(Fault::bad("values nest deeper than the supported depth"));
        }
        let mut items = Vec::new();
        match head {
            Head::Count(count) => {
                if count > self.input.remaining() {
                    return Err(Fault::bad(format!(
                        "an array declares {count} elements but the file is shorter"
                    )));
                }
                for _ in 0..count {
                    items.push(self.value(depth)?);
                }
            }
            Head::Indefinite => {
                while self.input.peek()? != Some(BREAK) {
                    items.push(self.value(depth)?);
                }
                self.input.byte()?;
            }
        }
        Ok(Json::Array(items))
    }

    fn string(&mut self, major: u8, head: Head) -> Result<Vec<u8>, Fault> {
        match head {
            Head::Count(count) => self.input.take(count),
            Head::Indefinite => {
                let mut whole = Vec::new();
                while self.input.peek()? != Some(BREAK) {
                    let first = self.input.byte()?;
                    if first >> 5 != major {
                        return Err(Fault::bad("a chunk of a chunked string has the wrong type"));
                    }
                    match self.argument(first & 0x1f)? {
                        Head::Count(count) => whole.extend(self.input.take(count)?),
                        Head::Indefinite => {
                            return Err(Fault::bad("chunked strings do not nest"));
                        }
                    }
                }
                self.input.byte()?;
                Ok(whole)
            }
        }
    }

    fn timestamp(&mut self) -> Result<Json, Fault> {
        let out_of_range = || Fault::bad("a timestamp is outside the supported range");
        let first = self.input.byte()?;
        let (major, info) = (first >> 5, first & 0x1f);
        if major == 7 {
            let micros = (self.float(info)? * 1_000_000.0).round();
            if !micros.is_finite() || micros.abs() >= i64::MAX as f64 {
                return Err(out_of_range());
            }
            return Ok(Json::Timestamp(micros as i64));
        }
        let Head::Count(count) = self.argument(info)? else {
            return Err(Fault::bad("tag 1 must wrap an integer or a float"));
        };
        let count = i64::try_from(count).map_err(|_| out_of_range())?;
        let seconds = match major {
            0 => count,
            1 => -1 - count,
            _ => return Err(Fault::bad("tag 1 must wrap an integer or a float")),
        };
        Ok(Json::Timestamp(micros(seconds, 0)?))
    }

    fn date_text(&mut self) -> Result<Json, Fault> {
        let first = self.input.byte()?;
        if first >> 5 != 3 {
            return Err(Fault::bad("tag 0 must wrap a text string"));
        }
        let head = self.argument(first & 0x1f)?;
        let date = text(self.string(3, head)?)?;
        let at = chrono::DateTime::parse_from_rfc3339(&date)
            .map_err(|_| Fault::bad("tag 0 does not hold an RFC 3339 date-time"))?;
        Ok(Json::Timestamp(micros(
            at.timestamp(),
            at.timestamp_subsec_nanos(),
        )?))
    }

    fn float(&mut self, info: u8) -> Result<f64, Fault> {
        match info {
            25 => {
                let bits = u16::from_be_bytes(self.input.take_array()?);
                Ok(half(bits))
            }
            26 => Ok(f64::from(f32::from_be_bytes(self.input.take_array()?))),
            27 => Ok(f64::from_be_bytes(self.input.take_array()?)),
            _ => Err(Fault::bad("tag 1 must wrap an integer or a float")),
        }
    }

    fn value(&mut self, depth: u32) -> Result<Json, Fault> {
        let mut wrappers = 0;
        loop {
            self.input.count_value()?;
            let first = self.input.byte()?;
            let (major, info) = (first >> 5, first & 0x1f);
            if major == 7 {
                return Ok(match info {
                    20 => Json::Bool(false),
                    21 => Json::Bool(true),
                    22 | 23 => Json::Null,
                    25..=27 => float(self.float(info)?)?,
                    31 => return Err(Fault::bad("a break appears outside an indefinite item")),
                    _ => return Err(Fault::bad("a simple value is not supported")),
                });
            }
            let head = self.argument(info)?;
            return Ok(match (major, head) {
                (0, Head::Count(value)) => unsigned(value),
                (1, Head::Count(value)) => match i64::try_from(value) {
                    Ok(value) => Json::Int(-1 - value),
                    Err(_) => Json::Num(format!("-{}", u128::from(value) + 1).into()),
                },
                (0 | 1, Head::Indefinite) => {
                    return Err(Fault::bad("an integer cannot have an indefinite length"))
                }
                (2, head) => Json::Bytes(self.string(2, head)?),
                (3, head) => Json::Str(text(self.string(3, head)?)?),
                (4, head) => self.array(head, depth + 1)?,
                (5, head) => Json::Object(self.map(head, depth + 1)?),
                (6, Head::Count(0)) => self.date_text()?,
                (6, Head::Count(1)) => self.timestamp()?,
                (6, Head::Count(SELF_DESCRIBE)) if wrappers < MAX_DECODE_DEPTH => {
                    wrappers += 1;
                    continue;
                }
                (6, Head::Count(SELF_DESCRIBE)) => {
                    return Err(Fault::bad("values nest deeper than the supported depth"))
                }
                (6, Head::Count(tag)) => {
                    return Err(Fault::bad(format!(
                        "tag {tag} is not supported; only the date-time tags (0 and 1) are"
                    )))
                }
                _ => return Err(Fault::bad("a tag cannot have an indefinite length")),
            });
        }
    }
}

fn half(bits: u16) -> f64 {
    let sign = if bits & 0x8000 == 0 { 1.0 } else { -1.0 };
    let exponent = i32::from((bits >> 10) & 0x1f);
    let fraction = f64::from(bits & 0x3ff);
    sign * match exponent {
        0 => fraction * 2f64.powi(-24),
        31 if fraction == 0.0 => f64::INFINITY,
        31 => f64::NAN,
        _ => (1.0 + fraction / 1024.0) * 2f64.powi(exponent - 15),
    }
}

impl<R: Read + Send> Records for Cbor<R> {
    fn offset(&self) -> u64 {
        self.input.offset()
    }

    fn next(&mut self) -> Result<Option<Record>, Fault> {
        if matches!(self.mode, Mode::Start) {
            self.start()?;
        }
        match self.mode {
            Mode::Done => Ok(None),
            Mode::Stream => {
                if self.input.peek()?.is_none() {
                    self.mode = Mode::Done;
                    return Ok(None);
                }
                self.record().map(Some)
            }
            Mode::Array(Some(0)) => self.finish(),
            Mode::Array(Some(left)) => {
                self.mode = Mode::Array(Some(left - 1));
                self.record().map(Some)
            }
            Mode::Array(None) => {
                if self.input.peek()? == Some(BREAK) {
                    self.input.byte()?;
                    return self.finish();
                }
                self.record().map(Some)
            }
            Mode::Start => unreachable!("start() leaves the start mode"),
        }
    }
}

impl<R: Read> Cbor<R> {
    fn finish(&mut self) -> Result<Option<Record>, Fault> {
        self.mode = Mode::Done;
        if self.input.peek()?.is_some() {
            return Err(Fault::bad("data follows the end of the array"));
        }
        Ok(None)
    }
}
