use std::io;
use std::path::Path;

use rust_xlsxwriter::{DocProperties, ExcelDateTime, Format, Workbook, Worksheet, XlsxError};

use super::rows::{Row, Rows, SCHEMA};

const EXCEL_EPOCH_DAYS: f64 = 25_569.0;
const DAY_MICROS: f64 = 86_400_000_000.0;

fn write_row(
    sheet: &mut Worksheet,
    line: u32,
    row: &Row,
    formats: &[Format; 2],
) -> Result<(), XlsxError> {
    sheet.write_number(line, 0, row.id as f64)?;
    sheet.write_number(line, 1, row.account_id as f64)?;
    sheet.write_number(line, 2, row.amount())?;
    sheet.write_number(line, 3, row.tax_rate())?;
    sheet.write_number(line, 4, row.quantity as f64)?;
    sheet.write_boolean(line, 5, row.active)?;
    sheet.write_number_with_format(line, 6, f64::from(row.days) + EXCEL_EPOCH_DAYS, &formats[0])?;
    sheet.write_number_with_format(
        line,
        7,
        row.micros as f64 / DAY_MICROS + EXCEL_EPOCH_DAYS,
        &formats[1],
    )?;
    sheet.write_string(line, 8, row.region)?;
    sheet.write_string(line, 9, row.category)?;
    sheet.write_string(line, 10, row.status)?;
    if let Some(note) = &row.note {
        sheet.write_string(line, 11, note)?;
    }
    Ok(())
}

fn build(path: &Path, rows: u64, seed: u64) -> Result<(), XlsxError> {
    let mut workbook = Workbook::new();
    workbook.set_properties(
        &DocProperties::new().set_creation_datetime(&ExcelDateTime::from_ymd(2024, 1, 1)?),
    );
    let formats = [
        Format::new().set_num_format("yyyy-mm-dd"),
        Format::new().set_num_format("yyyy-mm-dd hh:mm:ss"),
    ];
    let sheet = workbook.add_worksheet_with_low_memory()?;
    for (column, (name, _)) in SCHEMA.iter().enumerate() {
        sheet.write_string(0, column as u16, *name)?;
    }
    for (index, row) in Rows::new(seed).take(rows as usize).enumerate() {
        write_row(sheet, index as u32 + 1, &row, &formats)?;
    }
    workbook.save(path)
}

pub(crate) fn xlsx(path: &Path, rows: u64, seed: u64) -> io::Result<()> {
    build(path, rows, seed).map_err(io::Error::other)
}
