use arrow::array::{Array, StringArray};
use arrow::record_batch::RecordBatch;
use rust_xlsxwriter::{DocProperties, ExcelDateTime, Workbook};
use std::fs::OpenOptions;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;

use super::xlsx::{copy_package, panic_message, save_scratch, scratch_path, temp_unusable};
use super::Destination;
use crate::cancel::ConversionCancellation;
use crate::claim::ClaimedFile;
use crate::IqlebError;

pub(crate) struct TextSheet {
    pub(crate) name: String,
    pub(crate) batch: RecordBatch,
}

pub(crate) fn write(
    sheets: &[TextSheet],
    input: &Path,
    dest: Destination<'_>,
    cancellation: &ConversionCancellation,
) -> Result<(), IqlebError> {
    crate::scratch::file().map_err(|e| temp_unusable(&e))?;
    match catch_unwind(AssertUnwindSafe(|| {
        let _recovered = crate::panic_scope::enter();
        write_workbook(sheets, input, dest, cancellation)
    })) {
        Ok(result) => result,
        Err(payload) => Err(temp_unusable(panic_message(payload.as_ref()))),
    }
}

fn write_workbook(
    sheets: &[TextSheet],
    input: &Path,
    dest: Destination<'_>,
    cancellation: &ConversionCancellation,
) -> Result<(), IqlebError> {
    let foreign = |e: rust_xlsxwriter::XlsxError| IqlebError::write_foreign(dest.display, e);
    let mut workbook = Workbook::new();
    workbook.set_properties(
        &DocProperties::new()
            .set_creation_datetime(&ExcelDateTime::from_ymd(1980, 1, 1).map_err(foreign)?),
    );
    let (mut rows, mut columns, mut text_bytes) = (0u64, 0u64, 0u64);
    for sheet in sheets {
        let worksheet = workbook.add_worksheet();
        worksheet.set_name(&sheet.name).map_err(foreign)?;
        for column in 0..sheet.batch.num_columns() {
            let cells = sheet
                .batch
                .column(column)
                .as_any()
                .downcast_ref::<StringArray>()
                .expect("table columns are text");
            for row in 0..cells.len() {
                if cells.is_null(row) || cells.value(row).is_empty() {
                    continue;
                }
                text_bytes += cells.value(row).len() as u64;
                worksheet
                    .write_string(row as u32, column as u16, cells.value(row))
                    .map_err(foreign)?;
            }
        }
        rows += sheet.batch.num_rows() as u64;
        columns = columns.max(sheet.batch.num_columns() as u64);
    }

    let staged_scratch = ClaimedFile::create(&scratch_path(dest.path))
        .map_err(|e| IqlebError::write_error(dest.display, e))?;
    let mut scratch = OpenOptions::new()
        .read(true)
        .write(true)
        .open(staged_scratch.path())
        .map_err(|e| IqlebError::write_foreign(dest.display, e))?;
    save_scratch(
        &mut workbook,
        (rows, columns, text_bytes),
        u64::from(u32::MAX),
        &mut scratch,
        input,
        dest,
        cancellation,
    )?;
    let file = crate::claim::create_staged(dest.path)
        .map_err(|e| IqlebError::write_error(dest.display, e))?;
    copy_package(&scratch, file, input, dest, cancellation)
}
