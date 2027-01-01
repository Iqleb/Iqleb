use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use arrow::array::{Array, AsArray, RecordBatch};
use arrow::datatypes::{
    DataType, Date32Type, Float64Type, Int64Type, TimestampMicrosecondType, UInt64Type,
};
use calamine::Data;

use super::{mismatch_error, ColumnDigest, Mixer};
use crate::cancel::ConversionCancellation;
use crate::read::excel::xlsx_stream::walk_sheets;
use crate::read::{BatchSource, DECIMAL_SCALE_KEY};
use crate::verify::verify_read_failed;
use crate::write::xlsx::{LongNumbers, LAST_EXCEL_INSTANT_US};
use crate::IqlebError;

const US_PER_DAY: i64 = 86_400_000_000;
const UNIX_EPOCH_SERIAL: i64 = 25_569;
const FIRST_SERIAL_AFTER_1900_LEAP_BUG: i64 = 61;

enum Cell<'a> {
    Empty,
    Number(f64),
    Boolean(bool),
    Text(&'a str),
    Digits(i128),
    Error,
}

impl Cell<'_> {
    fn hash(&self, mixer: &mut Mixer) {
        match self {
            Cell::Empty => mixer.word(0),
            Cell::Number(number) => {
                mixer.word(1);
                mixer.word((number + 0.0).to_bits());
            }
            Cell::Boolean(value) => {
                mixer.word(2);
                mixer.word(u64::from(*value));
            }
            Cell::Text("") => mixer.word(0),
            Cell::Text(text) => {
                mixer.word(3);
                mixer.bytes(text.as_bytes());
            }
            Cell::Digits(value) => {
                mixer.word(3);
                mixer.bytes(value.to_string().as_bytes());
            }
            Cell::Error => mixer.word(4),
        }
    }
}

struct SheetDigest {
    group: usize,
    rows: u64,
    digest: ColumnDigest,
}

impl SheetDigest {
    fn new(group: usize, name: String) -> Self {
        Self {
            group,
            rows: 0,
            digest: ColumnDigest::named(name, String::new()),
        }
    }

    fn end_row(&mut self) {
        self.rows += 1;
        self.digest.end_row();
    }
}

pub(crate) struct SplitDigest {
    header: Vec<String>,
    decimals: Vec<bool>,
    long: LongNumbers,
    column: Option<usize>,
    rows_per_sheet: u64,
    groups: HashMap<Vec<u8>, usize>,
    open: HashMap<usize, usize>,
    sheets: Vec<SheetDigest>,
}

impl SplitDigest {
    fn push(&mut self, batch: &RecordBatch) {
        for row in 0..batch.num_rows() {
            let group = self.column.map_or(0, |column| {
                let next = self.groups.len();
                *self
                    .groups
                    .entry(group_key(batch.column(column).as_ref(), row))
                    .or_insert(next)
            });
            let index = match self.open.get(&group) {
                Some(index) if self.sheets[*index].rows < self.rows_per_sheet => *index,
                _ => {
                    self.open.insert(group, self.sheets.len());
                    self.sheets.push(SheetDigest::new(group, String::new()));
                    self.sheets.len() - 1
                }
            };
            let sheet = &mut self.sheets[index];
            for (array, decimal) in batch.columns().iter().zip(&self.decimals) {
                source_cell(array.as_ref(), row, *decimal, &self.long)
                    .hash(&mut sheet.digest.mixer);
            }
            sheet.end_row();
        }
    }
}

fn group_key(array: &dyn Array, row: usize) -> Vec<u8> {
    if array.is_null(row) {
        return Vec::new();
    }
    match array.data_type() {
        DataType::Int64 => array
            .as_primitive::<Int64Type>()
            .value(row)
            .to_le_bytes()
            .to_vec(),
        DataType::UInt64 => array
            .as_primitive::<UInt64Type>()
            .value(row)
            .to_le_bytes()
            .to_vec(),
        DataType::Float64 => {
            let value = array.as_primitive::<Float64Type>().value(row);
            let value = if value.is_nan() { f64::NAN } else { value };
            value.to_le_bytes().to_vec()
        }
        DataType::Boolean => vec![u8::from(array.as_boolean().value(row))],
        DataType::Date32 => array
            .as_primitive::<Date32Type>()
            .value(row)
            .to_le_bytes()
            .to_vec(),
        DataType::Timestamp(_, _) => array
            .as_primitive::<TimestampMicrosecondType>()
            .value(row)
            .to_le_bytes()
            .to_vec(),
        _ => array.as_string::<i32>().value(row).as_bytes().to_vec(),
    }
}

fn source_cell<'a>(
    array: &'a dyn Array,
    row: usize,
    decimal: bool,
    long: &LongNumbers,
) -> Cell<'a> {
    if array.is_null(row) {
        return Cell::Empty;
    }
    match array.data_type() {
        DataType::Int64 => integer_cell(array.as_primitive::<Int64Type>().value(row).into(), long),
        DataType::UInt64 => {
            integer_cell(array.as_primitive::<UInt64Type>().value(row).into(), long)
        }
        DataType::Float64 => match array.as_primitive::<Float64Type>().value(row) {
            value if value.is_finite() => Cell::Number(value),
            _ => Cell::Empty,
        },
        DataType::Boolean => Cell::Boolean(array.as_boolean().value(row)),
        DataType::Date32 => {
            let days = array.as_primitive::<Date32Type>().value(row);
            Cell::Number(serial_day(i64::from(days)))
        }
        DataType::Timestamp(_, _) => {
            let instant = array.as_primitive::<TimestampMicrosecondType>().value(row);
            let of_day = instant.min(LAST_EXCEL_INSTANT_US).rem_euclid(US_PER_DAY);
            Cell::Number(
                serial_day(instant.div_euclid(US_PER_DAY)) + of_day as f64 / US_PER_DAY as f64,
            )
        }
        _ => {
            let text = array.as_string::<i32>().value(row);
            match text.parse() {
                Ok(number) if decimal && !long.whole_decimal(text) => Cell::Number(number),
                _ => Cell::Text(text),
            }
        }
    }
}

fn integer_cell(value: i128, long: &LongNumbers) -> Cell<'static> {
    if long.holds(value) {
        Cell::Digits(value)
    } else {
        Cell::Number(value as f64)
    }
}

fn serial_day(unix_days: i64) -> f64 {
    let serial = unix_days + UNIX_EPOCH_SERIAL;
    (serial - i64::from(serial < FIRST_SERIAL_AFTER_1900_LEAP_BUG)) as f64
}

fn written_cell(cell: &Data) -> Cell<'_> {
    match cell {
        Data::Empty => Cell::Empty,
        Data::Int(number) => Cell::Number(*number as f64),
        Data::Float(number) => Cell::Number(*number),
        Data::DateTime(instant) => Cell::Number(instant.as_f64()),
        Data::Bool(value) => Cell::Boolean(*value),
        Data::String(text) | Data::DateTimeIso(text) | Data::DurationIso(text) => Cell::Text(text),
        Data::Error(_) => Cell::Error,
    }
}

pub(crate) type SharedSplitDigest = Arc<Mutex<SplitDigest>>;

pub(crate) fn tap(
    source: BatchSource,
    input: &Path,
    column: Option<usize>,
    rows_per_sheet: u32,
) -> (BatchSource, SharedSplitDigest) {
    let source = crate::binary::prepare_text(source, input);
    let fields = source.schema.fields();
    let digest = Arc::new(Mutex::new(SplitDigest {
        header: fields.iter().map(|field| field.name().clone()).collect(),
        decimals: fields
            .iter()
            .map(|field| field.metadata().contains_key(DECIMAL_SCALE_KEY))
            .collect(),
        long: LongNumbers::new(input, &source.schema),
        column,
        rows_per_sheet: u64::from(rows_per_sheet),
        groups: HashMap::new(),
        open: HashMap::new(),
        sheets: Vec::new(),
    }));
    let shared = digest.clone();
    let batches = source.batches.map(move |batch| {
        let batch = batch?;
        shared
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(&batch);
        Ok(batch)
    });
    (
        BatchSource {
            batches: Box::new(batches),
            ..source
        },
        digest,
    )
}

pub(crate) fn verify_staged(
    expected: &SharedSplitDigest,
    staged: &Path,
    display: &Path,
    cancellation: &ConversionCancellation,
) -> Result<(), IqlebError> {
    #[cfg(test)]
    super::before_compare(staged);
    let mut expected = expected.lock().unwrap_or_else(PoisonError::into_inner);
    if expected.sheets.is_empty() {
        expected.sheets.push(SheetDigest::new(0, String::new()));
    }
    expected.sheets.sort_by_key(|sheet| sheet.group);
    let columns = expected.header.len();
    let mut written: Vec<SheetDigest> = Vec::new();
    let mut wrong_header = None;
    walk_sheets(staged, cancellation, |sheet, row, cells| {
        let cell = |column| cells.get(column).map_or(Cell::Empty, written_cell);
        if row == 0 {
            written.push(SheetDigest::new(0, sheet.to_string()));
            let same = cells.len() <= columns
                && expected.header.iter().enumerate().all(|(column, name)| {
                    matches!(cell(column), Cell::Text(text) if text == name || (name.is_empty() && text == " "))
                });
            if !same {
                wrong_header.get_or_insert_with(|| sheet.to_string());
            }
            return;
        }
        let digest = written.last_mut().expect("a header row comes first");
        for column in 0..columns.max(cells.len()) {
            cell(column).hash(&mut digest.digest.mixer);
        }
        digest.end_row();
    })
    .map_err(|error| verify_read_failed(display, error))?;
    if let Some(sheet) = wrong_header {
        return Err(mismatch_error(
            display,
            format!("the header row of sheet '{sheet}' differs from the source"),
        ));
    }
    match first_difference(&mut expected.sheets, &mut written) {
        Some(detail) => Err(mismatch_error(display, detail)),
        None => Ok(()),
    }
}

fn first_difference(expected: &mut [SheetDigest], written: &mut [SheetDigest]) -> Option<String> {
    if expected.len() != written.len() {
        return Some(format!(
            "the output has {} sheet(s), expected {}",
            written.len(),
            expected.len()
        ));
    }
    expected
        .iter_mut()
        .zip(written)
        .find_map(|(wanted, found)| {
            let sheet = found.digest.name.clone();
            if wanted.rows != found.rows {
                return Some(format!(
                    "sheet '{sheet}' has {} row(s), expected {}",
                    found.rows, wanted.rows
                ));
            }
            wanted.digest.finish();
            found.digest.finish();
            wanted
                .digest
                .differing_rows(&found.digest, wanted.rows)
                .map(|place| format!("sheet '{sheet}' differs from the source {place}"))
        })
}

#[cfg(test)]
mod tests;
