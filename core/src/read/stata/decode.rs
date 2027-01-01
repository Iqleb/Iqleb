use std::path::Path;
use std::sync::Arc;

use arrow::array::{
    ArrayRef, Date32Array, Float64Array, Int64Array, StringArray, TimestampMicrosecondArray,
};
use arrow::datatypes::{DataType, TimeUnit};

use super::input::{invalid, uint_of, Input};
use super::layout::{Kind, Variable};
use super::strl::{Pointer, StrlIndex};
use super::text::decode_field;
use crate::binary::{encode, escape_mixed_text};
use crate::read::guard::{Budget, Charge};
use crate::read::BATCH_SIZE;
use crate::IqlebError;

pub(super) const MISSING_KINDS: usize = 27;
const STATA_EPOCH_DAYS: i64 = 3653;
const MILLIS_PER_DAY: i64 = 86_400_000;
const STRL_STAGE: &str = "Stata long strings";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Output {
    Int64,
    Float64,
    Utf8,
    Date,
    Timestamp,
}

impl Output {
    pub(super) fn plan(variable: &Variable) -> Self {
        let format = variable
            .display_format
            .trim_start_matches('%')
            .trim_start_matches('-');
        let day = format.starts_with("td")
            || (format.starts_with('d')
                && !format[1..].starts_with(|c: char| c.is_ascii_digit() || c == '.'));
        match variable.kind {
            Kind::Str(_) | Kind::StrL => Output::Utf8,
            _ if format.starts_with("tc") => Output::Timestamp,
            _ if day => Output::Date,
            Kind::Float | Kind::Double => Output::Float64,
            _ => Output::Int64,
        }
    }

    pub(super) fn data_type(self) -> DataType {
        match self {
            Output::Int64 => DataType::Int64,
            Output::Float64 => DataType::Float64,
            Output::Utf8 => DataType::Utf8,
            Output::Date => DataType::Date32,
            Output::Timestamp => DataType::Timestamp(TimeUnit::Microsecond, None),
        }
    }
}

fn signed(cell: &[u8], big_endian: bool) -> i64 {
    let shift = 64 - 8 * cell.len() as u32;
    ((uint_of(cell, big_endian) << shift) as i64) >> shift
}

fn extended(value: i64, first: i64) -> Option<usize> {
    (value >= first).then(|| ((value - first) as usize).min(26))
}

pub(super) fn missing_index(kind: Kind, cell: &[u8], big_endian: bool) -> Option<usize> {
    match kind {
        Kind::Byte => extended(signed(cell, big_endian), 101),
        Kind::Int => extended(signed(cell, big_endian), 32741),
        Kind::Long => extended(signed(cell, big_endian), 2_147_483_621),
        Kind::Float => {
            let bits = uint_of(cell, big_endian) as u32;
            let value = f32::from_bits(bits);
            if value.is_nan() {
                Some(0)
            } else {
                (value >= f32::from_bits(0x7f00_0000))
                    .then(|| (((bits - 0x7f00_0000) >> 11) as usize).min(26))
            }
        }
        Kind::Double => {
            let bits = uint_of(cell, big_endian);
            let value = f64::from_bits(bits);
            if value.is_nan() {
                Some(0)
            } else {
                (value >= f64::from_bits(0x7fe0_0000_0000_0000))
                    .then(|| (((bits - 0x7fe0_0000_0000_0000) >> 40) as usize).min(26))
            }
        }
        Kind::Str(_) | Kind::StrL => None,
    }
}

fn number(kind: Kind, cell: &[u8], big_endian: bool, output: Output) -> Option<f64> {
    if missing_index(kind, cell, big_endian).is_some() {
        return None;
    }
    Some(match kind {
        Kind::Float if output == Output::Timestamp => {
            f64::from(f32::from_bits(uint_of(cell, big_endian) as u32))
        }
        Kind::Float => f32::from_bits(uint_of(cell, big_endian) as u32)
            .to_string()
            .parse()
            .unwrap_or(f64::NAN),
        Kind::Double => f64::from_bits(uint_of(cell, big_endian)),
        _ => signed(cell, big_endian) as f64,
    })
}

pub(super) struct Chunk<'a> {
    pub(super) bytes: &'a [u8],
    pub(super) rows: usize,
    pub(super) first_row: u64,
}

pub(super) struct Decoder<'a> {
    pub(super) path: &'a Path,
    pub(super) row_len: usize,
    pub(super) big_endian: bool,
    pub(super) utf8: bool,
    pub(super) strls: Option<&'a mut StrlIndex>,
    pub(super) budget: &'a Budget,
    pub(super) held: Vec<Charge>,
    pub(super) pointer: Pointer,
    pub(super) input: &'a mut Input,
}

fn cells<'c>(
    chunk: &'c Chunk<'_>,
    row_len: usize,
    variable: &Variable,
) -> impl Iterator<Item = &'c [u8]> {
    let offset = variable.offset;
    let width = variable.kind.width();
    chunk
        .bytes
        .chunks_exact(row_len)
        .take(chunk.rows)
        .map(move |row| &row[offset..offset + width])
}

impl Decoder<'_> {
    pub(super) fn column(
        &mut self,
        chunk: &Chunk<'_>,
        variable: &Variable,
        output: Output,
    ) -> Result<ArrayRef, IqlebError> {
        let kind = variable.kind;
        let big = self.big_endian;
        let cells = cells(chunk, self.row_len, variable);
        Ok(match output {
            Output::Int64 => Arc::new(Int64Array::from_iter(cells.map(|cell| {
                missing_index(kind, cell, big)
                    .is_none()
                    .then(|| signed(cell, big))
            }))),
            Output::Float64 => Arc::new(Float64Array::from_iter(
                cells.map(|cell| number(kind, cell, big, output)),
            )),
            Output::Date => {
                let days = cells
                    .map(|cell| {
                        number(kind, cell, big, output)
                            .map(|day| {
                                let day = self.whole(day, variable, i64::from(i32::MAX))?;
                                i32::try_from(day - STATA_EPOCH_DAYS)
                                    .map_err(|_| self.unrepresentable(variable))
                            })
                            .transpose()
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                Arc::new(Date32Array::from(days))
            }
            Output::Timestamp => {
                let stamps = cells
                    .map(|cell| {
                        number(kind, cell, big, output)
                            .map(|millis| {
                                self.whole(millis, variable, i64::MAX / 1000)?
                                    .checked_sub(STATA_EPOCH_DAYS * MILLIS_PER_DAY)
                                    .and_then(|unix| unix.checked_mul(1000))
                                    .ok_or_else(|| self.unrepresentable(variable))
                            })
                            .transpose()
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                Arc::new(TimestampMicrosecondArray::from(stamps))
            }
            Output::Utf8 => {
                let cells: Vec<&[u8]> = cells.collect();
                self.text(&cells, chunk.first_row, variable)?
            }
        })
    }

    fn whole(&self, value: f64, variable: &Variable, limit: i64) -> Result<i64, IqlebError> {
        if value.fract() == 0.0 && value.abs() <= limit as f64 {
            Ok(value as i64)
        } else {
            Err(self.unrepresentable(variable))
        }
    }

    fn unrepresentable(&self, variable: &Variable) -> IqlebError {
        invalid(
            self.path,
            format!(
                "column '{}' is declared {} but holds a value that is not a whole, representable count",
                variable.name, variable.display_format
            ),
        )
    }

    fn text(
        &mut self,
        cells: &[&[u8]],
        first_row: u64,
        variable: &Variable,
    ) -> Result<ArrayRef, IqlebError> {
        let mut values: Vec<String> = Vec::with_capacity(cells.len().min(BATCH_SIZE));
        for (index, cell) in cells.iter().enumerate() {
            let decoded = match (variable.kind, self.strls.as_deref_mut()) {
                (Kind::StrL, Some(strls)) => {
                    let (version, position) = self.pointer.split(cell, self.big_endian);
                    let mixed = strls.holds_binary;
                    match strls.fetch(self.input, version, position)? {
                        Some(strl) => {
                            let text = if strl.binary {
                                Some(encode(&strl.bytes))
                            } else if mixed {
                                decode_field(&strl.bytes, self.utf8)
                                    .map(|text| escape_mixed_text(&text))
                            } else {
                                decode_field(&strl.bytes, self.utf8)
                            };
                            let len = text.as_ref().map_or(0, String::len) as u64;
                            self.held.push(self.budget.reserve(STRL_STAGE, len * 2)?);
                            text
                        }
                        None => Some(String::new()),
                    }
                }
                (Kind::StrL, None) => None,
                _ => decode_field(cell, self.utf8),
            };
            values.push(decoded.ok_or_else(|| {
                invalid(
                    self.path,
                    format!(
                        "column '{}' holds text that is not valid {} at row {}",
                        variable.name,
                        if self.utf8 { "UTF-8" } else { "Windows-1252" },
                        first_row + index as u64 + 1
                    ),
                )
            })?);
        }
        Ok(Arc::new(StringArray::from_iter_values(values)))
    }
}
