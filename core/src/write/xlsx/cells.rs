use arrow::array::{Array, AsArray};
use arrow::datatypes::{
    DataType, Date32Type, Field, Float64Type, SchemaRef, TimeUnit, TimestampMicrosecondType,
};
use arrow::record_batch::RecordBatch;
use chrono::Datelike;
use rust_xlsxwriter::{Format, FormatAlign, IntoExcelDateTime, Worksheet, XlsxError};
use std::ops::RangeInclusive;
use std::path::Path;

use super::{
    check_cell_length, numbers_as_text_note, precision_note, Destination, LongNumbers,
    XLSX_MAX_COLUMNS,
};
use crate::note::columns::counted_columns_note;
use crate::read::dimensions::counted;
use crate::read::excel::serial_fits_a_millisecond_column;
use crate::read::DECIMAL_SCALE_KEY;
use crate::write::integer_at;
use crate::{IqlebError, Note, NoteKind};

const EXCEL_MAX_DECIMALS: i64 = 30;
const MIN_CELL_XML_BYTES: u64 = "<c r=\"A2\"></c>".len() as u64;

pub(super) struct Cells {
    schema: SchemaRef,
    bold: Format,
    date_format: Format,
    ts_format: Format,
    blank_format: Format,
    decimal_formats: Vec<Option<Format>>,
    text_bytes: u64,
    number_text_bytes: u64,
    cells: u64,
    long: LongNumbers,
    as_text: Vec<u64>,
    rounded: Vec<u64>,
    decimals_rounded: Vec<u64>,
    collapsed: Vec<u64>,
    whole_seconds_off: Vec<u64>,
    snaps: Vec<bool>,
    past_last_instant: bool,
    non_finite: Vec<u64>,
}

impl Cells {
    pub(super) fn new(schema: SchemaRef, input: &Path) -> Self {
        let columns = schema.fields().len();
        Self {
            bold: Format::new().set_bold(),
            date_format: Format::new().set_num_format("yyyy-mm-dd"),
            ts_format: Format::new().set_num_format("yyyy-mm-dd hh:mm:ss"),
            blank_format: Format::new().set_align(FormatAlign::Left),
            decimal_formats: schema
                .fields()
                .iter()
                .map(|field| decimal_format(field))
                .collect(),
            text_bytes: 0,
            number_text_bytes: 0,
            cells: 0,
            long: LongNumbers::new(input, &schema),
            as_text: vec![0; columns.min(XLSX_MAX_COLUMNS)],
            rounded: vec![0; columns.min(XLSX_MAX_COLUMNS)],
            decimals_rounded: vec![0; columns.min(XLSX_MAX_COLUMNS)],
            collapsed: vec![0; columns.min(XLSX_MAX_COLUMNS)],
            whole_seconds_off: vec![0; columns.min(XLSX_MAX_COLUMNS)],
            snaps: vec![true; columns.min(XLSX_MAX_COLUMNS)],
            past_last_instant: false,
            non_finite: vec![0; columns.min(XLSX_MAX_COLUMNS)],
            schema,
        }
    }

    pub(super) fn start_sheet(
        &self,
        worksheet: &mut Worksheet,
        widths: &[f64],
    ) -> Result<(), XlsxError> {
        worksheet.set_formula_result_default("");
        for (col, (field, width)) in self.schema.fields().iter().zip(widths).enumerate() {
            let header = if field.name().is_empty() {
                " "
            } else {
                field.name()
            };
            worksheet.write_string_with_format(0, col as u16, header, &self.bold)?;
            worksheet.set_column_width(col as u16, *width)?;
        }
        Ok(())
    }

    pub(super) fn text_bytes(&self, sheets: u64) -> u64 {
        let header: u64 = self
            .schema
            .fields()
            .iter()
            .map(|field| field.name().len() as u64)
            .sum();
        self.text_bytes + header * sheets
    }

    pub(super) fn least_xml_bytes(&self) -> u64 {
        self.cells * MIN_CELL_XML_BYTES + self.text_bytes - self.number_text_bytes
    }

    pub(super) fn write_row(
        &mut self,
        worksheet: &mut Worksheet,
        sheet_row: u32,
        (batch, row): (&RecordBatch, usize),
        source_row: u64,
        input: &Path,
        dest: Destination<'_>,
    ) -> Result<usize, IqlebError> {
        let Self {
            schema,
            date_format,
            ts_format,
            blank_format,
            decimal_formats,
            text_bytes,
            number_text_bytes,
            cells,
            long,
            as_text,
            rounded,
            decimals_rounded,
            collapsed,
            whole_seconds_off,
            snaps,
            past_last_instant,
            non_finite,
            ..
        } = self;
        let mut text_len = 0;
        let mut wrote_a_cell = false;
        for (col, decimal_format) in decimal_formats.iter().enumerate() {
            let array = batch.column(col);
            if array.is_null(row) {
                continue;
            }
            let col16 = col as u16;
            let column = schema.field(col).name();
            match array.data_type() {
                DataType::Int64 | DataType::UInt64 => {
                    let value = integer_at(array, row);
                    if long.holds(value) {
                        as_text[col] += 1;
                        let digits = value.to_string();
                        text_len += digits.len();
                        *text_bytes += digits.len() as u64;
                        worksheet.write_string(sheet_row, col16, digits)
                    } else {
                        rounded[col] += u64::from(!is_exact(value));
                        worksheet.write_number(sheet_row, col16, value as f64)
                    }
                }
                DataType::Float64 => {
                    let value = array.as_primitive::<Float64Type>().value(row);
                    if !value.is_finite() {
                        non_finite[col] += 1;
                        continue;
                    }
                    worksheet.write_number(sheet_row, col16, value)
                }
                DataType::Boolean => {
                    worksheet.write_boolean(sheet_row, col16, array.as_boolean().value(row))
                }
                DataType::Date32 => {
                    let days = array.as_primitive::<Date32Type>().value(row);
                    let date = crate::nested::render_date32(days, input, column)?.date();
                    if !EXCEL_YEARS.contains(&date.year()) {
                        return Err(excel_date_out_of_range(input, column, date));
                    }
                    worksheet.write_datetime_with_format(sheet_row, col16, date, date_format)
                }
                DataType::Timestamp(TimeUnit::Microsecond, None) => {
                    let us = array.as_primitive::<TimestampMicrosecondType>().value(row);
                    let (serial, exact, whole_second_off) = timestamp_to_serial(us, input, column)?;
                    collapsed[col] += u64::from(!exact && !whole_second_off);
                    whole_seconds_off[col] += u64::from(whole_second_off);
                    *past_last_instant |= us > LAST_EXCEL_INSTANT_US;
                    snaps[col] = snaps[col] && serial_fits_a_millisecond_column(serial);
                    worksheet.write_number_with_format(sheet_row, col16, serial, ts_format)
                }
                _ => {
                    let text = array.as_string::<i32>().value(row);
                    if text.is_empty() {
                        continue;
                    }
                    check_cell_length(input, column, col, source_row, text)?;
                    text_len += text.len();
                    *text_bytes += text.len() as u64;
                    as_text[col] += u64::from(long.marked(col));
                    match (decimal_format, text.parse::<f64>()) {
                        (Some(_), Ok(_)) if long.whole_decimal(text) => {
                            as_text[col] += 1;
                            worksheet.write_string(sheet_row, col16, text)
                        }
                        (Some(format), Ok(number)) => {
                            *number_text_bytes += text.len() as u64;
                            decimals_rounded[col] +=
                                u64::from(!decimal_digits_survive(text, number));
                            worksheet.write_number_with_format(sheet_row, col16, number, format)
                        }
                        _ => worksheet.write_string(sheet_row, col16, text),
                    }
                }
            }
            .map_err(|e| IqlebError::write_foreign(dest.display, e))?;
            *cells += 1;
            wrote_a_cell = true;
        }
        if !wrote_a_cell {
            worksheet
                .write_formula_with_format(sheet_row, 0, "=\"\"", blank_format)
                .map_err(|e| IqlebError::write_foreign(dest.display, e))?;
        }
        Ok(text_len)
    }

    pub(super) fn into_notes(self) -> Vec<Note> {
        let Self {
            schema,
            as_text,
            rounded,
            decimals_rounded,
            mut collapsed,
            whole_seconds_off,
            snaps,
            past_last_instant,
            non_finite,
            ..
        } = self;
        for ((count, off), snaps) in collapsed.iter_mut().zip(whole_seconds_off).zip(snaps) {
            *count += if snaps { 0 } else { off };
        }
        let fields = schema.fields();
        let affected = |counts: Vec<u64>| -> Vec<(String, u64)> {
            fields
                .iter()
                .zip(counts)
                .filter(|(_, count)| *count > 0)
                .map(|(field, count)| (field.name().clone(), count))
                .collect()
        };
        [
            integer_precision_note(affected(rounded)),
            decimal_precision_note(affected(decimals_rounded)),
            timestamp_precision_note(affected(collapsed), past_last_instant),
            non_finite_note(affected(non_finite)),
            numbers_as_text_note(affected(as_text)),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}

fn is_exact(value: i128) -> bool {
    (value as f64) as i128 == value
}

fn decimal_digits_survive(text: &str, number: f64) -> bool {
    let significant = |mantissa: &str| {
        mantissa
            .chars()
            .filter(char::is_ascii_digit)
            .collect::<String>()
            .trim_matches('0')
            .to_string()
    };
    let shortest = format!("{number:e}");
    significant(text) == significant(shortest.split('e').next().unwrap_or_default())
}

fn integer_precision_note(affected: Vec<(String, u64)>) -> Option<Note> {
    precision_note(
        affected,
        NoteKind::IntegerPrecision,
        "integer",
        "an XLSX number can't hold an integer past 2^53 exactly.",
    )
}

fn decimal_precision_note(affected: Vec<(String, u64)>) -> Option<Note> {
    precision_note(
        affected,
        NoteKind::DecimalPrecision,
        "decimal",
        "an XLSX number holds only about 15 significant digits.",
    )
}

fn timestamp_precision_note(affected: Vec<(String, u64)>, past_last_instant: bool) -> Option<Note> {
    let last_instant = if past_last_instant {
        " Timestamps after 9999-12-31 23:59:59.999, the last instant Excel holds, are written as that instant."
    } else {
        ""
    };
    counted_columns_note(affected, NoteKind::TimestampPrecision, |total, listed| {
        format!(
            "Rounded {} to the nearest representable Excel date serial in {listed} — a double-precision serial can't hold every microsecond at far dates, so distinct timestamps can be written as identical cells.{last_instant}",
            counted(total, "timestamp")
        )
    })
}

fn non_finite_note(affected: Vec<(String, u64)>) -> Option<Note> {
    counted_columns_note(affected, NoteKind::NonFiniteEmptied, |total, listed| {
        format!(
            "Wrote {} as empty cells in {listed} — an XLSX number \
             can't hold them, and a text cell would turn the column into text.",
            counted(total, "NaN or infinite float")
        )
    })
}

fn decimal_format(field: &Field) -> Option<Format> {
    if field.data_type() != &DataType::Utf8 {
        return None;
    }
    let scale = field
        .metadata()
        .get(DECIMAL_SCALE_KEY)?
        .parse::<i64>()
        .ok()?;
    let code = if scale <= 0 {
        "0".to_string()
    } else {
        format!("0.{}", "0".repeat(scale.min(EXCEL_MAX_DECIMALS) as usize))
    };
    Some(Format::new().set_num_format(code))
}

fn timestamp_to_serial(
    us: i64,
    path: &Path,
    column: &str,
) -> Result<(f64, bool, bool), IqlebError> {
    let dt = crate::nested::render_timestamp_us(us, path, column)?;
    if !EXCEL_YEARS.contains(&dt.year()) {
        return Err(excel_date_out_of_range(
            path,
            column,
            dt.format("%Y-%m-%dT%H:%M:%S%.f"),
        ));
    }
    let date_serial = dt.date().to_excel_serial_date();
    let us_of_day = us.rem_euclid(US_PER_DAY);
    let serial = date_serial
        + us.min(LAST_EXCEL_INSTANT_US).rem_euclid(US_PER_DAY) as f64 / US_PER_DAY as f64;
    let recovered = ((serial - date_serial) * US_PER_DAY as f64).round() as i64;
    let exact = recovered == us_of_day;
    let whole_second_off = !exact
        && us_of_day % US_PER_SECOND == 0
        && recovered.abs_diff(us_of_day) < US_PER_SECOND as u64 / 2;
    Ok((serial, exact, whole_second_off))
}

fn excel_date_out_of_range(path: &Path, column: &str, value: impl ToString) -> IqlebError {
    IqlebError::ExcelDateOutOfRange {
        path: path.display().to_string(),
        column: column.to_string(),
        value: value.to_string().trim_start_matches('+').to_string(),
    }
}

const EXCEL_YEARS: RangeInclusive<i32> = 1900..=9999;
const US_PER_DAY: i64 = 86_400_000_000;
const US_PER_SECOND: i64 = 1_000_000;
pub(crate) const LAST_EXCEL_INSTANT_US: i64 = 253_402_300_799_999_000;
