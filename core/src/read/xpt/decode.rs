use std::path::Path;
use std::sync::Arc;

use arrow::array::{ArrayRef, Date32Array, Float64Array, StringArray, TimestampMicrosecondArray};
use arrow::datatypes::{DataType, TimeUnit};

use super::input::invalid;
use super::layout::{decode_text, Variable};
use crate::read::BATCH_SIZE;
use crate::{InputEncoding, IqlebError};

pub(super) const MISSING_KINDS: usize = 28;
const SAS_EPOCH_DAYS: i64 = 3653;
const MICROS_PER_DAY: i64 = 86_400_000_000;
const DATE_FORMATS: [&str; 10] = [
    "DATE", "MONYY", "WORDDATE", "WORDDATX", "WEEKDATE", "WEEKDATX", "EURDFDE", "E8601DA",
    "B8601DA", "IS8601DA",
];
const SEPARATED_DATE_FORMATS: [&str; 3] = ["DDMMYY", "MMDDYY", "YYMMDD"];
const SEPARATORS: [&str; 7] = ["", "B", "C", "D", "N", "P", "S"];
const DATETIME_FORMATS: [&str; 6] = [
    "DATETIME", "DATEAMPM", "MDYAMPM", "E8601DT", "B8601DT", "IS8601DT",
];

fn is_date(format: &str) -> bool {
    DATE_FORMATS.contains(&format)
        || SEPARATED_DATE_FORMATS.iter().any(|base| {
            format
                .strip_prefix(base)
                .is_some_and(|separator| SEPARATORS.contains(&separator))
        })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Output {
    Float64,
    Utf8,
    Date,
    Timestamp,
}

impl Output {
    pub(super) fn plan(variable: &Variable) -> Self {
        let name = variable
            .format
            .trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
        match name {
            _ if !variable.numeric => Output::Utf8,
            _ if DATETIME_FORMATS.contains(&name) => Output::Timestamp,
            _ if is_date(name) => Output::Date,
            _ => Output::Float64,
        }
    }

    pub(super) fn data_type(self) -> DataType {
        match self {
            Output::Float64 => DataType::Float64,
            Output::Utf8 => DataType::Utf8,
            Output::Date => DataType::Date32,
            Output::Timestamp => DataType::Timestamp(TimeUnit::Microsecond, None),
        }
    }
}

pub(super) fn missing_index(cell: &[u8]) -> Option<usize> {
    let kind = match cell[0] {
        b'.' => 0,
        b'_' => 1,
        letter @ b'A'..=b'Z' => 2 + usize::from(letter - b'A'),
        _ => return None,
    };
    cell[1..].iter().all(|b| *b == 0).then_some(kind)
}

pub(super) fn ibm_to_f64(cell: &[u8]) -> f64 {
    let mut full = [0u8; 8];
    full[..cell.len()].copy_from_slice(cell);
    let bits = u64::from_be_bytes(full);
    let fraction = bits & 0x00ff_ffff_ffff_ffff;
    if fraction == 0 {
        return 0.0;
    }
    let power = 4 * (((bits >> 56) & 0x7f) as i32 - 64) - 56;
    let value = fraction as f64 * f64::from_bits(((1023 + power) as u64) << 52);
    if bits >> 63 == 1 {
        -value
    } else {
        value
    }
}

fn number(cell: &[u8]) -> Option<f64> {
    missing_index(cell).is_none().then(|| ibm_to_f64(cell))
}

pub(super) struct Chunk<'a> {
    pub(super) bytes: &'a [u8],
    pub(super) rows: usize,
    pub(super) first_row: u64,
}

pub(super) struct Decoder<'a> {
    pub(super) path: &'a Path,
    pub(super) row_len: usize,
    pub(super) encoding: Option<InputEncoding>,
}

impl Decoder<'_> {
    pub(super) fn column(
        &self,
        chunk: &Chunk<'_>,
        variable: &Variable,
        output: Output,
    ) -> Result<ArrayRef, IqlebError> {
        let offset = variable.offset;
        let end = offset + variable.width;
        let cells = chunk
            .bytes
            .chunks_exact(self.row_len)
            .take(chunk.rows)
            .map(|row| &row[offset..end]);
        Ok(match output {
            Output::Float64 => Arc::new(Float64Array::from_iter(cells.map(number))),
            Output::Date => {
                let days = cells
                    .map(|cell| {
                        number(cell)
                            .map(|day| {
                                let day = self.whole(day, variable, i64::from(i32::MAX))?;
                                i32::try_from(day - SAS_EPOCH_DAYS)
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
                        number(cell)
                            .map(|seconds| {
                                let micros = (seconds * 1e6).round();
                                if micros.abs() >= i64::MAX as f64 / 2.0 {
                                    return Err(self.unrepresentable(variable));
                                }
                                Ok(micros as i64 - SAS_EPOCH_DAYS * MICROS_PER_DAY)
                            })
                            .transpose()
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                Arc::new(TimestampMicrosecondArray::from(stamps))
            }
            Output::Utf8 => {
                let mut values = Vec::with_capacity(chunk.rows.min(BATCH_SIZE));
                for (index, cell) in cells.enumerate() {
                    let text = decode_text(self.encoding, cell).map_err(|reason| {
                        invalid(
                            self.path,
                            format!(
                                "column '{}' holds text that {reason} at row {}",
                                variable.name,
                                chunk.first_row + index as u64 + 1
                            ),
                        )
                    })?;
                    values.push(text);
                }
                Arc::new(StringArray::from(values))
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
                "column '{}' is declared {} but holds a value that is not a representable date or datetime",
                variable.name, variable.format
            ),
        )
    }
}
