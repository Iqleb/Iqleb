// XLSX writer.

use arrow::datatypes::Schema;
use rust_xlsxwriter::{DocProperties, ExcelDateTime, Workbook, XlsxError};
use std::any::Any;
use std::cell::Cell;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

mod cells;
mod parts;
mod sheet_names;
mod split;
mod split_column;

use cells::Cells;
pub(crate) use cells::LAST_EXCEL_INSTANT_US;
use parts::Parts;
pub(crate) use parts::MAX_SHEETS;
pub(crate) use sheet_names::split_sheet_names;
pub(crate) use split::Split;

use super::first_failure::FirstFailure as CancellableFile;
use super::{xlsx_widths, Destination};
use crate::cancel::{self, ConversionCancellation};
use crate::claim::ClaimedFile;
use crate::convert::SheetReport;
use crate::error::bounded_name;
use crate::format::InputFormat;
use crate::note::listed_counts;
use crate::progress::{Progress, ProgressThrottle};
use crate::read::dimensions::counted;
use crate::read::guard::human_bytes;
use crate::read::BatchSource;
use crate::{IqlebError, Note, NoteDetail, NoteKind};

type Outcome = (Vec<Note>, Vec<SheetReport>);

static ONE_SPLIT: Mutex<()> = Mutex::new(());

pub(crate) const XLSX_MAX_DATA_ROWS: u64 = 1_048_575;
const XLSX_MAX_COLUMNS: usize = 16_384;
const XLSX_MAX_CELL_CHARS: usize = 32_767;
const ZIP_ENTRY_LIMIT: u64 = u32::MAX as u64;
const CELL_XML_MAX_BYTES: u64 = 128;
const TEXT_XML_MAX_FACTOR: u64 = 8;
const APP_PART_MAX_BYTES: u64 = 65_536;
const STAGING_SUFFIX: &str = ".iqleb-tmp";
const MADE_BY_HOST_OFFSET: u64 = 5;
const APP_PART: &str = "docProps/app.xml";
const APPLICATION: &str = "<Application>Iqleb</Application>";
const EXCEL_APPLICATION: &str = "<Application>Microsoft Excel</Application>";
const EXCEL_APP_VERSION: &str = "<AppVersion>12.0000</AppVersion>";

pub(crate) fn check_cell_length(
    input: &Path,
    column: &str,
    position: usize,
    row: u64,
    text: &str,
) -> Result<(), IqlebError> {
    if text.len() <= XLSX_MAX_CELL_CHARS {
        return Ok(());
    }
    let length = text.chars().count();
    if length > XLSX_MAX_CELL_CHARS {
        return Err(IqlebError::ExcelCellLength {
            path: input.display().to_string(),
            column: bounded_name(column),
            position: position as u64 + 1,
            row,
            line: None,
            length: length as u64,
        });
    }
    Ok(())
}

pub(crate) fn check_row_limit(rows: u64) -> Result<(), IqlebError> {
    if rows > XLSX_MAX_DATA_ROWS {
        Err(IqlebError::ExcelRowLimit {
            rows,
            at_least: false,
        })
    } else {
        Ok(())
    }
}

pub(crate) fn check_column_count(columns: usize) -> Result<(), IqlebError> {
    if columns > XLSX_MAX_COLUMNS {
        return Err(IqlebError::ExcelColumnLimit {
            columns: columns as u64,
        });
    }
    Ok(())
}

pub(crate) fn write<F: FnMut(Progress)>(
    source: BatchSource,
    input: &Path,
    dest: Destination<'_>,
    progress: &mut ProgressThrottle<F>,
    cancellation: &ConversionCancellation,
    split: Option<Split>,
) -> Result<Outcome, IqlebError> {
    let _turn = split
        .is_some()
        .then(|| ONE_SPLIT.lock().unwrap_or_else(PoisonError::into_inner));
    crate::scratch::file().map_err(|e| temp_unusable(&e))?;
    let staged = Cell::new(0);
    match catch_unwind(AssertUnwindSafe(|| {
        let _recovered = crate::panic_scope::enter();
        write_workbook(
            source,
            input,
            dest,
            progress,
            cancellation,
            split,
            &staged,
            ZIP_ENTRY_LIMIT,
        )
    })) {
        Ok(result) => result,
        Err(payload) => Err(temp_unusable(with_space_needed(
            panic_message(payload.as_ref()),
            staged.get(),
        ))),
    }
}

fn with_space_needed(cause: String, staged: u64) -> String {
    let codes: &[i32] = if cfg!(windows) { &[39, 112] } else { &[28] };
    let full = codes
        .iter()
        .any(|code| std::io::Error::from_raw_os_error(*code).to_string() == cause);
    if full && staged > 0 {
        format!(
            "{cause}; the sheets need at least {} there",
            human_bytes(staged)
        )
    } else {
        cause
    }
}

fn scratch_refused(error: &XlsxError) -> bool {
    matches!(error, XlsxError::TempFileError(_, cause) if crate::scratch::denied(cause))
}

pub(super) fn temp_unusable(cause: impl ToString) -> IqlebError {
    IqlebError::temp_unusable("the workbook's staged rows", cause)
}

pub(super) fn panic_message(payload: &(dyn Any + Send)) -> String {
    let message = payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "the XLSX writer failed".to_string());
    system_text(message)
}

pub(crate) fn system_text(message: String) -> String {
    message
        .split_once("Os { code: ")
        .and_then(|(_, rest)| rest.split_once(',')?.0.parse().ok())
        .map_or(message, |code| {
            std::io::Error::from_raw_os_error(code).to_string()
        })
}

#[allow(clippy::too_many_arguments)]
fn write_workbook<F: FnMut(Progress)>(
    source: BatchSource,
    input: &Path,
    dest: Destination<'_>,
    progress: &mut ProgressThrottle<F>,
    cancellation: &ConversionCancellation,
    mut split: Option<Split>,
    staged: &Cell<u64>,
    zip64_at: u64,
) -> Result<Outcome, IqlebError> {
    let source = crate::binary::prepare_text(source, input);
    let mut workbook = Workbook::new();
    workbook.set_properties(
        &DocProperties::new().set_creation_datetime(
            &ExcelDateTime::from_ymd(1980, 1, 1)
                .map_err(|e| IqlebError::write_foreign(dest.display, e))?,
        ),
    );
    let columns = source.schema.fields().len();
    check_column_count(columns)?;
    for (col, field) in source.schema.fields().iter().enumerate() {
        check_cell_length(input, field.name(), col, 0, field.name())?;
    }

    let mut batches = source.batches.peekable();
    let first_batch = batches.peek().and_then(|batch| batch.as_ref().ok());
    let widths = xlsx_widths::column_widths(&source.schema, first_batch);
    let mut cells = Cells::new(source.schema.clone(), input);
    let mut parts = Parts::new(workbook, dest, columns);
    parts.add(0, |worksheet| cells.start_sheet(worksheet, &widths))?;
    let rows_per_sheet = split
        .as_ref()
        .map_or(XLSX_MAX_DATA_ROWS as u32, |split| split.rows_per_sheet);

    let mut rows: u64 = 0;
    for batch in batches {
        let batch = batch?;
        let batch_rows = batch.num_rows() as u64;
        if split.is_none() && rows + batch_rows > XLSX_MAX_DATA_ROWS {
            return Err(IqlebError::ExcelRowLimit {
                rows: rows + batch_rows,
                at_least: true,
            });
        }
        let mut group_of = split
            .as_mut()
            .map(|split| split.group_of(&batch))
            .transpose()
            .map_err(|e| IqlebError::write_foreign(dest.display, e))?;
        for row in 0..batch.num_rows() {
            let group = group_of.as_mut().map_or(0, |group_of| group_of(row));
            let index = match parts.with_room(group, rows_per_sheet) {
                Some(index) => index,
                None => parts.add(group, |worksheet| cells.start_sheet(worksheet, &widths))?,
            };
            rows += 1;
            let (worksheet, sheet_row) = parts.next_row(index)?;
            let text = cells.write_row(worksheet, sheet_row, (&batch, row), rows, input, dest)?;
            staged.set(cells.least_xml_bytes());
            parts.hold(index, text, input)?;
        }
        progress.add(batch_rows);
    }

    let sheets = parts.len() as u64;
    let is_split = split.is_some();
    let (mut workbook, written) = parts.finish(split.and_then(Split::into_values))?;
    let staged_scratch = ClaimedFile::create(&scratch_path(dest.path))
        .map_err(|e| IqlebError::write_error(dest.display, e))?;
    let mut scratch = OpenOptions::new()
        .read(true)
        .write(true)
        .open(staged_scratch.path())
        .map_err(|e| IqlebError::write_foreign(dest.display, e))?;
    save_scratch(
        &mut workbook,
        (rows + sheets, columns as u64, cells.text_bytes(sheets)),
        zip64_at,
        &mut scratch,
        input,
        dest,
        cancellation,
    )?;
    let file = crate::claim::create_staged(dest.path)
        .map_err(|e| IqlebError::write_error(dest.display, e))?;
    copy_package(&scratch, file, input, dest, cancellation)?;
    Ok((
        cells.into_notes(),
        if is_split { written } else { Vec::new() },
    ))
}

pub(super) fn scratch_path(staged: &Path) -> PathBuf {
    let name = staged
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let stem = name.strip_suffix(STAGING_SUFFIX).unwrap_or(&name);
    staged.with_file_name(format!("{stem}e{STAGING_SUFFIX}"))
}

pub(super) fn save_scratch<W: Write + Seek + Send>(
    workbook: &mut Workbook,
    (rows, columns, text_bytes): (u64, u64, u64),
    zip64_at: u64,
    scratch: W,
    input: &Path,
    dest: Destination<'_>,
    cancellation: &ConversionCancellation,
) -> Result<(), IqlebError> {
    workbook.use_zip_large_file(zip64_needed(rows, columns, text_bytes, zip64_at));
    let mut scratch = CancellableFile::new(scratch, cancellation);
    let saved = workbook.save_to_writer(&mut scratch);
    let failure = scratch.take_failure();
    saved_or_failed(
        saved.map_err(|e| e.to_string()),
        failure,
        input,
        dest,
        cancellation,
    )
}

pub(super) fn copy_package<W: Write + Seek>(
    scratch: &File,
    staged: W,
    input: &Path,
    dest: Destination<'_>,
    cancellation: &ConversionCancellation,
) -> Result<(), IqlebError> {
    let mut out = CancellableFile::new(staged, cancellation);
    let renamed = catch_unwind(AssertUnwindSafe(|| rename_application(scratch, &mut out)))
        .unwrap_or_else(|payload| Err(panic_message(payload.as_ref()).into()));
    let failure = out.take_failure();
    saved_or_failed(
        renamed.map_err(|e| e.to_string()),
        failure,
        input,
        dest,
        cancellation,
    )
}

fn saved_or_failed(
    result: Result<(), String>,
    failure: Option<std::io::Error>,
    input: &Path,
    dest: Destination<'_>,
    cancellation: &ConversionCancellation,
) -> Result<(), IqlebError> {
    match (result, failure) {
        (Ok(()), None) => Ok(()),
        (result, failure) => Err(if cancellation.is_cancelled() {
            cancel::cancelled(input, cancel::ENCODE)
        } else {
            let cause = failure.map(|e| e.to_string());
            IqlebError::write_foreign(dest.display, cause.unwrap_or_else(|| result.unwrap_err()))
        }),
    }
}

fn name_the_unix_host(mut workbook: &File) -> Result<(), Box<dyn std::error::Error>> {
    let package = ZipArchive::new(workbook)?;
    for index in 0..package.len() {
        let header = package.by_index_data(index)?.central_header_start();
        workbook.seek(SeekFrom::Start(header + MADE_BY_HOST_OFFSET))?;
        workbook.write_all(&[zip::System::Unix as u8])?;
    }
    Ok(())
}

fn rename_application<W: Write + Seek>(
    workbook: &File,
    out: W,
) -> Result<(), Box<dyn std::error::Error>> {
    name_the_unix_host(workbook)?;
    let mut source = ZipArchive::new(workbook)?;
    let mut target = ZipWriter::new(out);
    for index in 0..source.len() {
        let raw = source.by_index_raw(index)?;
        if raw.name()?.as_ref() != APP_PART {
            target.raw_copy_file(raw)?;
            continue;
        }
        drop(raw);
        let mut part = source.by_index(index)?;
        let mut xml = String::new();
        (&mut part)
            .take(APP_PART_MAX_BYTES)
            .read_to_string(&mut xml)?;
        let options = SimpleFileOptions::default()
            .compression_method(part.compression())
            .last_modified_time(part.last_modified().unwrap_or_default())
            .unix_permissions(part.unix_mode().unwrap_or(0o644))
            .system(zip::System::Unix);
        target.start_file(APP_PART, options)?;
        target.write_all(
            xml.replacen(EXCEL_APPLICATION, APPLICATION, 1)
                .replacen(EXCEL_APP_VERSION, "", 1)
                .as_bytes(),
        )?;
    }
    target.finish()?;
    Ok(())
}

fn zip64_needed(rows: u64, columns: u64, text_bytes: u64, zip64_at: u64) -> bool {
    sheet_xml_bound(rows, columns, text_bytes) >= zip64_at
}

fn sheet_xml_bound(rows: u64, columns: u64, text_bytes: u64) -> u64 {
    rows * columns * CELL_XML_MAX_BYTES + text_bytes * TEXT_XML_MAX_FACTOR
}

const LARGEST_NUMBER_CELL_INTEGER: u128 = 999_999_999_999_999;

pub(crate) const NUMBERS_AS_TEXT_MARK: &str = "iqleb.numbers_as_text";

pub(crate) struct LongNumbers {
    workbook: bool,
    marked: Vec<bool>,
}

impl LongNumbers {
    pub(crate) fn new(input: &Path, schema: &Schema) -> Self {
        Self {
            workbook: InputFormat::from_path(input).is_ok_and(|format| format.is_workbook()),
            marked: schema
                .fields()
                .iter()
                .map(|field| field.metadata().contains_key(NUMBERS_AS_TEXT_MARK))
                .collect(),
        }
    }

    pub(crate) fn holds(&self, value: i128) -> bool {
        !self.workbook && value.unsigned_abs() > LARGEST_NUMBER_CELL_INTEGER
    }

    pub(super) fn marked(&self, column: usize) -> bool {
        self.marked[column]
    }

    pub(crate) fn whole_decimal(&self, text: &str) -> bool {
        let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
        fraction.bytes().all(|b| b == b'0')
            && whole
                .parse::<i128>()
                .map_or(whole.trim_start_matches('-').len() > 15, |value| {
                    self.holds(value)
                })
    }
}

pub(super) fn numbers_as_text_note(affected: Vec<(String, u64)>) -> Option<Note> {
    if affected.is_empty() {
        return None;
    }
    let total = affected.iter().map(|(_, count)| count).sum();
    Some(Note::new(
        format!(
            "Wrote {} as text in {} so every digit is kept — a spreadsheet number holds only 15 digits, and SUM skips these cells.",
            counted(total, "value"),
            listed_counts(&affected)
        ),
        NoteDetail {
            columns: affected.into_iter().map(|(column, _)| column).collect(),
            count: Some(total),
            ..NoteDetail::new(NoteKind::NumbersAsText)
        },
    ))
}

pub(crate) fn precision_note(
    affected: Vec<(String, u64)>,
    kind: NoteKind,
    noun: &str,
    reason: &str,
) -> Option<Note> {
    if affected.is_empty() {
        return None;
    }
    let total = affected.iter().map(|(_, count)| count).sum();
    let listed = listed_counts(&affected);
    Some(Note::new(
        format!(
            "Rounded {} to the nearest double-precision number in {listed} — {reason}",
            counted(total, noun)
        ),
        NoteDetail {
            columns: affected.into_iter().map(|(column, _)| column).collect(),
            count: Some(total),
            ..NoteDetail::new(kind)
        },
    ))
}

#[cfg(test)]
mod sheet_names_tests;
#[cfg(test)]
mod split_column_tests;
#[cfg(test)]
mod split_tests;
#[cfg(test)]
mod tests;
