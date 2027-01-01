//! Excel workbook readers and sheet selection.

use arrow::datatypes::{Field, Schema, SchemaRef};
use calamine::{
    open_workbook, Data, Error as CalamineError, Range, Reader, SheetType, SheetVisible, Sheets,
};
use std::fs::File;
use std::io::{BufReader, Read, Seek};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

mod cells;
mod central_headers;
mod damaged;
pub(crate) mod direction;
mod element_depth;
mod ods;
pub(crate) mod ods_stream;
mod sax;
pub(crate) mod shared_strings;
pub(crate) mod styles;
mod superscript;
pub(crate) mod utf8_parts;
mod workbook;
mod xls;
mod xlsb;
mod xlsx_legacy;
mod xlsx_open;
pub(crate) mod xlsx_stream;

pub(crate) use cells::serial_fits_a_millisecond_column;
use cells::{
    build_batch, cell_to_string, drops_fraction_digits, is_out_of_range_serial, kind_of,
    out_of_range_serials_note, truncated_fractions_note, with_workbook_path, TemporalColumn,
};

use super::dimensions::{
    check_declared_cells, check_measured_extent, check_ods_document, ods_content_ceiling,
};
use super::guard::{acquire_legacy_memory_budget, check_zip_expansion, Budget};
use super::{text_parallel, BatchSource, BATCH_SIZE, DISCOVERY_TICK};
use crate::cancel::{self, ConversionCancellation};
use crate::format::{InputFormat, Sheet, SheetKind, SheetSelector};
use crate::types::{check_duplicate_columns, ColKind, UiType};
use crate::{Detail, IqlebError, Note, Ours};

pub(crate) const OLE_MAGIC: [u8; 4] = [0xD0, 0xCF, 0x11, 0xE0];
const ODS_MIMETYPE: &str = "application/vnd.oasis.opendocument.spreadsheet";
const SNIFFED_HEAD_BYTES: u64 = 512;
const MIMETYPE_READ_LIMIT: u64 = 1 << 20;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Xls,
    Xlsx,
    Xlsb,
    Ods,
}

struct Sniffed {
    kind: Option<Kind>,
    head: Vec<u8>,
}

fn detect_workbook(path: &Path) -> Result<Sniffed, IqlebError> {
    let mut file = File::open(path).map_err(|e| IqlebError::io(path, e))?;
    let mut head = Vec::new();
    (&mut file)
        .take(SNIFFED_HEAD_BYTES)
        .read_to_end(&mut head)
        .and_then(|_| file.rewind())
        .map_err(|e| IqlebError::io(path, e))?;
    let kind = if head.starts_with(&OLE_MAGIC) {
        Some(Kind::Xls)
    } else {
        zip_kind_of(path, crate::shared_archive::open(path))?
    };
    Ok(Sniffed { kind, head })
}

impl Sniffed {
    fn refusal(&self, path: &Path) -> IqlebError {
        if has_unreadable_mimetype(path) {
            return damaged_package(path);
        }
        IqlebError::InvalidData {
            path: path.display().to_string(),
            expected: Detail::name("an Excel or ODS workbook"),
            detail: Detail::ours(Ours::WorkbookDamaged {
                message: xls::describe_bare_stream(&self.head)
                    .unwrap_or_else(|| describe_non_workbook(&self.head).to_owned()),
            }),
        }
    }
}

fn sniff_before_zip_checks(path: &Path) -> Result<Sniffed, IqlebError> {
    let sniffed = detect_workbook(path)?;
    if sniffed.kind.is_none() && !sniffed.head.starts_with(b"PK") {
        return Err(sniffed.refusal(path));
    }
    if sniffed.kind.is_none()
        && crate::shared_archive::open(path).is_err_and(|e| is_damaged_package(&e))
    {
        return Err(IqlebError::InvalidData {
            path: path.display().to_string(),
            expected: Detail::name(package_name(path)),
            detail: Detail::ours(Ours::ZipPackageDamaged),
        });
    }
    Ok(sniffed)
}

fn has_unreadable_mimetype(path: &Path) -> bool {
    crate::shared_archive::open(path).is_ok_and(|mut archive| {
        archive.by_name("mimetype").is_ok_and(|entry| {
            entry
                .take(MIMETYPE_READ_LIMIT)
                .read_to_end(&mut Vec::new())
                .is_err()
        })
    })
}

fn is_damaged_package(error: &zip::result::ZipError) -> bool {
    match error {
        zip::result::ZipError::InvalidArchive(_) | zip::result::ZipError::UnsupportedArchive(_) => {
            true
        }
        zip::result::ZipError::Io(io) => io.kind() == std::io::ErrorKind::UnexpectedEof,
        _ => false,
    }
}

fn package_name(path: &Path) -> String {
    let extension = path
        .extension()
        .map(|extension| extension.to_string_lossy().to_ascii_lowercase());
    match extension.as_deref() {
        Some(extension @ ("xlsx" | "xlsm" | "xltx" | "xltm" | "xlam" | "xlsb")) => {
            format!("an Excel (.{extension}) workbook")
        }
        Some("ods") => "an OpenDocument (.ods) spreadsheet".into(),
        _ => "an Excel or ODS workbook".into(),
    }
}

pub(crate) fn damaged_package(path: &Path) -> IqlebError {
    IqlebError::InvalidData {
        path: path.display().to_string(),
        expected: Detail::name(package_name(path)),
        detail: Detail::ours(Ours::ExcelUndecodable),
    }
}

fn check_ods_unless_xls(
    path: &Path,
    sniffed: &Sniffed,
    memory_budget_bytes: u64,
) -> Result<(), IqlebError> {
    if sniffed.kind == Some(Kind::Xls) {
        return Ok(());
    }
    check_ods_document(path, memory_budget_bytes)
}

fn zip_workbook_kind(path: &Path) -> Option<Kind> {
    zip_kind_of(path, crate::shared_archive::open(path))
        .ok()
        .flatten()
}

#[cfg(test)]
pub(crate) static KIND_SNIFFS: std::sync::Mutex<Vec<std::path::PathBuf>> =
    std::sync::Mutex::new(Vec::new());

fn zip_kind_of(
    path: &Path,
    opened: zip::result::ZipResult<crate::shared_archive::Archive>,
) -> Result<Option<Kind>, IqlebError> {
    match opened {
        Ok(archive) => {
            let sniff = || {
                #[cfg(test)]
                KIND_SNIFFS
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push(path.to_path_buf());
                workbook_kind_in(archive)
            };
            Ok(match crate::shared_archive::memo(path) {
                Some(memo) => *memo.kind.get_or_init(sniff),
                None => sniff(),
            })
        }
        Err(zip::result::ZipError::Io(io)) if crate::error::is_out_of_descriptors(&io) => {
            Err(IqlebError::io(path, io))
        }
        Err(_) => Ok(None),
    }
}

fn workbook_kind_in(mut archive: crate::shared_archive::Archive) -> Option<Kind> {
    let names: Vec<String> = archive
        .file_names()
        .filter_map(Result::ok)
        .map(|name| name.to_ascii_lowercase())
        .collect();
    let mut mimetype = String::new();
    if let Ok(entry) = archive.by_name("mimetype") {
        entry.take(128).read_to_string(&mut mimetype).ok()?;
    }
    if mimetype.trim() == ODS_MIMETYPE {
        Some(Kind::Ods)
    } else if names.iter().any(|name| name.ends_with("workbook.bin")) {
        Some(Kind::Xlsb)
    } else if names
        .iter()
        .any(|name| name.starts_with("xl/") || name.ends_with("workbook.xml"))
    {
        Some(Kind::Xlsx)
    } else if names.iter().any(|name| name == "content.xml") {
        Some(Kind::Ods)
    } else {
        None
    }
}

fn describe_non_workbook(head: &[u8]) -> &'static str {
    let text = String::from_utf8_lossy(head).to_ascii_lowercase();
    let text = text.trim_start_matches('\u{feff}').trim_start();
    if ["<html", "<!doctype html", "<head", "<body"]
        .iter()
        .any(|tag| text.starts_with(tag))
    {
        "looks like an HTML page"
    } else if text.starts_with("<?xml") {
        "looks like an XML document"
    } else if head.starts_with(b"PK") {
        "looks like a ZIP package that holds no workbook"
    } else {
        "not a workbook"
    }
}

fn open_workbook_by_content(
    path: &Path,
    source: &Path,
    sniffed: &Sniffed,
    budget: &Budget,
) -> Result<Sheets<BufReader<File>>, IqlebError> {
    let failed = |error: CalamineError| calamine_failure(path, error);
    let Some(kind) = sniffed.kind else {
        return Err(sniffed.refusal(path));
    };
    match kind {
        Kind::Xls => {
            let normalized = xls::normalized(path, budget)?;
            contained(path, "XLS", || {
                open_workbook(normalized.as_ref().map_or(path, |file| file.path()))
                    .map(Sheets::Xls)
                    .map_err(|e| failed(CalamineError::Xls(e)))
            })
        }
        Kind::Xlsx => {
            xlsx_open::check(path, budget)?;
            open_workbook(path)
                .map(Sheets::Xlsx)
                .map_err(|e| failed(CalamineError::Xlsx(e)))
        }
        Kind::Xlsb => contained(path, "XLSB", || {
            open_workbook(source)
                .map(Sheets::Xlsb)
                .map_err(|e| failed(CalamineError::Xlsb(e)))
        }),
        Kind::Ods => open_workbook(source)
            .map(Sheets::Ods)
            .map_err(|e| failed(CalamineError::Ods(e))),
    }
}

fn contained<T>(
    path: &Path,
    expected: &'static str,
    read: impl FnOnce() -> Result<T, IqlebError>,
) -> Result<T, IqlebError> {
    catch_unwind(AssertUnwindSafe(|| {
        let _recovered = crate::panic_scope::enter();
        read()
    }))
    .unwrap_or_else(|_| Err(undecodable(path, expected)))
}

fn undecodable(path: &Path, expected: &'static str) -> IqlebError {
    IqlebError::InvalidData {
        path: path.display().to_string(),
        expected: Detail::name(expected),
        detail: Detail::ours(Ours::ExcelUndecodable),
    }
}

fn calamine_failure(path: &Path, error: CalamineError) -> IqlebError {
    let expected = match &error {
        CalamineError::Xls(_) => "XLS",
        CalamineError::Xlsb(_) => "XLSB",
        _ => return IqlebError::read(path, error),
    };
    if damaged::is_operating_system_error(&error.to_string()) {
        return IqlebError::read(path, error);
    }
    match damaged::in_our_words(path, IqlebError::read(path, error)) {
        IqlebError::ReadFailed { .. } => undecodable(path, expected),
        worded => worded,
    }
}

fn sheet_range(
    path: &Path,
    workbook: &mut Sheets<BufReader<File>>,
    sheet: &str,
) -> Result<Range<Data>, IqlebError> {
    let expected = match workbook {
        Sheets::Xls(_) => "XLS",
        Sheets::Xlsb(_) => "XLSB",
        _ => {
            return workbook
                .worksheet_range(sheet)
                .map_err(|e| IqlebError::read(path, e))
        }
    };
    contained(path, expected, || {
        workbook
            .worksheet_range(sheet)
            .map_err(|e| calamine_failure(path, e))
    })
}

fn streams(path: &Path, format: InputFormat) -> Result<bool, IqlebError> {
    Ok(match detect_workbook(path)?.kind {
        Some(kind) => kind == Kind::Xlsx,
        None => format == InputFormat::Xlsx,
    })
}

fn refuse_encrypted(path: &Path) -> Result<(), IqlebError> {
    let encrypted = match detect_workbook(path)?.kind {
        Some(Kind::Xls) => xls::is_encrypted(path)?,
        Some(Kind::Ods) => ods::content_is_encrypted(path),
        _ => false,
    };
    if encrypted {
        return Err(IqlebError::DocumentRefused {
            path: path.display().to_string(),
            code: "encrypted",
            stage: "workbook-preflight",
            message: "workbook is password-protected; remove the password and try again".into(),
        });
    }
    Ok(())
}

pub(crate) fn sheets_by_content(
    path: &Path,
    format: InputFormat,
) -> Result<Vec<Sheet>, IqlebError> {
    staged_sheets_by_content(path, format).map_err(|error| damaged::in_our_words(path, error))
}

fn staged_sheets_by_content(path: &Path, format: InputFormat) -> Result<Vec<Sheet>, IqlebError> {
    refuse_encrypted(path)?;
    let Some(staged) = utf8_parts::stage(path)? else {
        return sheets_of_package(path, format);
    };
    sheets_of_package(staged.path(), format).map_err(|error| error.with_path(staged.path(), path))
}

fn sheets_of_package(path: &Path, format: InputFormat) -> Result<Vec<Sheet>, IqlebError> {
    if streams(path, format)? {
        sheets_streaming(path)
    } else {
        sheets(path)
    }
}

pub(crate) fn open_by_content(
    path: &Path,
    format: InputFormat,
    selector: Option<&SheetSelector>,
    cancellation: &ConversionCancellation,
) -> Result<BatchSource, IqlebError> {
    let stamp = text_parallel::stamp(path)?;
    let mut source = open_staged_by_content(path, format, selector, cancellation)
        .map_err(|error| text_parallel::changed_or(path, &stamp, error))
        .map_err(|error| damaged::in_our_words(path, error))?;
    text_parallel::ensure_unchanged(path, &stamp)?;
    source.batches = text_parallel::guard_until_end(path.to_path_buf(), stamp, source.batches);
    Ok(source)
}

fn open_staged_by_content(
    path: &Path,
    format: InputFormat,
    selector: Option<&SheetSelector>,
    cancellation: &ConversionCancellation,
) -> Result<BatchSource, IqlebError> {
    refuse_encrypted(path)?;
    let Some(staged) = utf8_parts::stage(path)? else {
        return open_package(path, format, selector, cancellation);
    };
    let (from, to) = (staged.path().to_path_buf(), path.to_path_buf());
    let mut source = open_package(&from, format, selector, cancellation)
        .map_err(|error| error.with_path(&from, &to))?;
    source.batches = Box::new(source.batches.map(move |batch| {
        let _staged = &staged;
        batch.map_err(|error| error.with_path(&from, &to))
    }));
    Ok(source)
}

fn open_package(
    path: &Path,
    format: InputFormat,
    selector: Option<&SheetSelector>,
    cancellation: &ConversionCancellation,
) -> Result<BatchSource, IqlebError> {
    if streams(path, format)? {
        open_streaming(path, selector, cancellation)
    } else {
        open(path, selector, cancellation)
    }
}

pub(crate) fn sheets(path: &Path) -> Result<Vec<Sheet>, IqlebError> {
    let memory_budget = acquire_legacy_memory_budget();
    sheets_within(path, memory_budget.bytes())
}

fn sheets_within(path: &Path, memory_budget_bytes: u64) -> Result<Vec<Sheet>, IqlebError> {
    check_zip_expansion(path, memory_budget_bytes)?;
    element_depth::check_package_depths(path)?;
    let sniffed = sniff_before_zip_checks(path)?;
    check_ods_unless_xls(path, &sniffed, memory_budget_bytes)?;
    let staged = ods_staged(path, &sniffed, memory_budget_bytes)?;
    let source = staged.as_ref().map_or(path, |(file, _)| file.path());
    let budget = Budget::new(path, memory_budget_bytes);
    let workbook = open_workbook_by_content(path, source, &sniffed, &budget)?;
    listed(path, workbook.sheets_metadata())
}

pub(crate) fn check_listed_selector(
    path: &Path,
    format: InputFormat,
    selector: Option<&SheetSelector>,
) -> Result<(), IqlebError> {
    if !streams(path, format).unwrap_or(false) {
        return Ok(());
    }
    match xlsx_stream::sheets(path) {
        Some(Ok(sheets)) => resolve_sheet(path, &sheets, selector).map(drop),
        _ => Ok(()),
    }
}

pub(crate) fn ods_growth_refused(path: &Path, ceiling: u64, input: u64, cap: u64) -> IqlebError {
    ods::staging_refused(path, ceiling, ods::Refusal::Growth { input, cap })
}

pub(crate) fn ods_rewrite_cap(ceiling: u64) -> u64 {
    ods::rewrite_cap(ceiling) as u64
}

fn ods_staged(
    path: &Path,
    sniffed: &Sniffed,
    memory_budget_bytes: u64,
) -> Result<Option<(crate::claim::StagedTemp, bool)>, IqlebError> {
    let Some(Kind::Ods) = sniffed.kind else {
        return Ok(None);
    };
    let ceiling = ods_content_ceiling(memory_budget_bytes);
    ods::staged(path, ceiling).map_err(|refusal| ods::staging_refused(path, ceiling, refusal))
}

fn sheets_streaming(path: &Path) -> Result<Vec<Sheet>, IqlebError> {
    xlsx_stream::sheets(path).unwrap_or_else(|| sheets(path))
}

fn open_streaming(
    path: &Path,
    selector: Option<&SheetSelector>,
    cancellation: &ConversionCancellation,
) -> Result<BatchSource, IqlebError> {
    xlsx_stream::open(path, selector, cancellation)
        .unwrap_or_else(|| open(path, selector, cancellation))
}

fn listed(path: &Path, metadata: &[calamine::Sheet]) -> Result<Vec<Sheet>, IqlebError> {
    if metadata.is_empty() {
        if let Some(problem) = ods_content_problem(path) {
            return Err(IqlebError::read_detail(
                path,
                Detail::ods_refused(format!("content.xml: {problem}")),
            ));
        }
        if let Some(error) = missing_workbook_part(path) {
            return Err(error);
        }
    }
    Ok(metadata
        .iter()
        .map(|sheet| Sheet {
            name: sheet.name.clone(),
            kind: match sheet.typ {
                SheetType::ChartSheet => SheetKind::Chart,
                SheetType::DialogSheet => SheetKind::Dialog,
                SheetType::MacroSheet => SheetKind::Macro,
                _ => SheetKind::Worksheet,
            },
            hidden: sheet.visible != SheetVisible::Visible,
        })
        .collect())
}

fn missing_workbook_part(path: &Path) -> Option<IqlebError> {
    let part_missing = zip_workbook_kind(path) == Some(Kind::Xlsx)
        && crate::shared_archive::open(path).is_ok_and(|archive| {
            !archive.file_names().any(|name| {
                name.is_ok_and(|name| name.to_ascii_lowercase().ends_with("workbook.xml"))
            })
        });
    part_missing.then(|| IqlebError::InvalidData {
        path: path.display().to_string(),
        expected: Detail::name(package_name(path)),
        detail: Detail::workbook_damaged("the package has no xl/workbook.xml part"),
    })
}

fn ods_content_problem(path: &Path) -> Option<&'static str> {
    if zip_workbook_kind(path) != Some(Kind::Ods) {
        return None;
    }
    let mut archive = crate::shared_archive::open(path).ok()?;
    let mut head = Vec::new();
    archive
        .by_name("content.xml")
        .ok()?
        .take(64)
        .read_to_end(&mut head)
        .ok()?;
    let head = head.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&head);
    match head.iter().find(|byte| !byte.is_ascii_whitespace()) {
        None => Some("the part is empty"),
        Some(b'<') => None,
        Some(_) => Some("the part is not an XML document"),
    }
}

pub(crate) fn resolve_sheet(
    path: &Path,
    sheets: &[Sheet],
    selector: Option<&SheetSelector>,
) -> Result<String, IqlebError> {
    let sheet = match selector {
        None | Some(SheetSelector::All) => sheets
            .iter()
            .find(|sheet| sheet.kind.holds_cells() && !sheet.hidden)
            .or_else(|| sheets.iter().find(|sheet| sheet.kind.holds_cells()))
            .or(sheets.first())
            .ok_or(IqlebError::SheetIndexOutOfRange { index: 0, count: 0 })?,
        Some(SheetSelector::Index(i)) => {
            let digits = i.to_string();
            sheets
                .iter()
                .find(|sheet| sheet.name == digits)
                .or_else(|| sheets.get(*i))
                .ok_or(IqlebError::SheetIndexOutOfRange {
                    index: *i,
                    count: sheets.len(),
                })?
        }
        Some(SheetSelector::Numeric { text, index }) => sheets
            .iter()
            .find(|sheet| sheet.name == *text)
            .or_else(|| sheets.get(*index))
            .ok_or(IqlebError::SheetIndexOutOfRange {
                index: *index,
                count: sheets.len(),
            })?,
        Some(SheetSelector::Name(name)) => sheets
            .iter()
            .find(|sheet| sheet.name == *name)
            .ok_or_else(|| IqlebError::SheetNotFound {
                name: name.clone(),
                available: crate::inspect::available_names(
                    sheets.iter().map(|sheet| sheet.name.as_str()),
                    "--list-sheets",
                ),
            })?,
    };
    let sheet_name = sheet.name.clone();
    let refusal = match sheet.kind {
        SheetKind::Worksheet => None,
        SheetKind::Chart => Some(Ours::SheetIsChart { sheet: sheet_name }),
        SheetKind::Dialog => Some(Ours::SheetIsDialog { sheet: sheet_name }),
        SheetKind::Macro => Some(Ours::SheetIsMacro { sheet: sheet_name }),
    };
    if let Some(refusal) = refusal {
        return Err(IqlebError::EmptyInput {
            path: path.display().to_string(),
            detail: Detail::ours(refusal),
        });
    }
    Ok(sheet.name.clone())
}

const BLANK_SHEET_PROBES: usize = 16;
const BLANK_SHEET_PROBE_BYTES: u64 = 16 * 1024 * 1024;

fn sheet_chosen_note(
    path: &Path,
    sheets: &[Sheet],
    chosen: &str,
    selector: Option<&SheetSelector>,
) -> Option<Note> {
    if selector.is_some() {
        return None;
    }
    let others: Vec<&str> = sheets
        .iter()
        .filter(|sheet| sheet.kind.holds_cells() && sheet.name != chosen)
        .map(|sheet| sheet.name.as_str())
        .collect();
    if others.is_empty() {
        return None;
    }
    let probed = &others[..others.len().min(BLANK_SHEET_PROBES)];
    let blank = workbook::blank_sheets(path, probed, BLANK_SHEET_PROBE_BYTES);
    Note::sheet_chosen(chosen, others.len() - blank, "sheet")
}

pub(crate) fn sheet_may_hold_data(path: &Path, sheet: &str, budget: &mut u64) -> bool {
    workbook::part_holds_values(path, sheet, budget).unwrap_or(true)
}

pub(crate) struct Loaded {
    workbook: Mutex<Sheets<BufReader<File>>>,
    sheets: Vec<Sheet>,
    corrections: OnceLock<ods::SheetCorrections>,
    package_intact: OnceLock<bool>,
    xls_index: OnceLock<Option<xls::Index>>,
    normalized: Option<crate::claim::StagedTemp>,
    corrections_from_copy: bool,
}

impl Loaded {
    fn source<'a>(&'a self, path: &'a Path) -> &'a Path {
        self.normalized
            .as_ref()
            .filter(|_| self.corrections_from_copy)
            .map_or(path, |file| file.path())
    }
}

#[cfg(test)]
pub(crate) use xls::INDEX_OPENS;

const MAX_PREALLOCATED_COLUMNS: usize = 16 * 1024;

#[cfg(test)]
pub(crate) static LOADS: Mutex<Vec<std::path::PathBuf>> = Mutex::new(Vec::new());

#[cfg(test)]
pub(crate) static SCANS: Mutex<Vec<std::path::PathBuf>> = Mutex::new(Vec::new());

fn ods_corrections(path: &Path, only: Option<&str>) -> ods::SheetCorrections {
    #[cfg(test)]
    SCANS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(path.to_path_buf());
    ods::corrections(path, only)
}

fn load(path: &Path, budget: &Budget) -> Result<Loaded, IqlebError> {
    let memory_budget_bytes = budget.limit();
    #[cfg(test)]
    LOADS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(path.to_path_buf());
    check_zip_expansion(path, memory_budget_bytes)?;
    element_depth::check_package_depths(path)?;
    let sniffed = sniff_before_zip_checks(path)?;
    check_ods_unless_xls(path, &sniffed, memory_budget_bytes)?;
    let (normalized, corrections_from_copy) = match sniffed.kind {
        Some(Kind::Xlsb) => (xlsb::normalize(path, budget)?, false),
        _ => ods_staged(path, &sniffed, memory_budget_bytes)?
            .map_or((None, false), |(file, renamed)| (Some(file), renamed)),
    };
    if sniffed.kind == Some(Kind::Xlsx) {
        element_depth::check_all_parts(path)?;
    }
    let source = normalized.as_ref().map_or(path, |file| file.path());
    let workbook = open_workbook_by_content(path, source, &sniffed, budget)?;
    let sheets = listed(path, workbook.sheets_metadata())?;
    Ok(Loaded {
        sheets,
        workbook: Mutex::new(workbook),
        corrections: OnceLock::new(),
        package_intact: OnceLock::new(),
        xls_index: OnceLock::new(),
        normalized,
        corrections_from_copy,
    })
}

fn read_once<'a, T>(
    turn: &Mutex<Sheets<BufReader<File>>>,
    kept: &'a OnceLock<T>,
    read: impl FnOnce() -> Result<T, IqlebError>,
) -> Result<&'a T, IqlebError> {
    if let Some(value) = kept.get() {
        return Ok(value);
    }
    let _turn = turn.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(value) = kept.get() {
        return Ok(value);
    }
    let value = read()?;
    Ok(kept.get_or_init(|| value))
}

pub(crate) fn open(
    path: &Path,
    selector: Option<&SheetSelector>,
    cancellation: &ConversionCancellation,
) -> Result<BatchSource, IqlebError> {
    let memory_budget = acquire_legacy_memory_budget();
    let budget = Budget::new(path, memory_budget.bytes());
    let (loaded, kept) = crate::shared_archive::workbook(path, || load(path, &budget))?;
    let sheet = resolve_sheet(path, &loaded.sheets, selector)?;
    check_declared_cells(path, &sheet, budget.remaining())?;
    let measured_rows = check_measured_extent(path, &sheet, budget.remaining())?;
    let (mut range, is_ods, is_xls, is_xlsb) = {
        let mut workbook = loaded
            .workbook
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Sheets::Xlsx(workbook) = &mut *workbook {
            xlsx_legacy::check(path, workbook, &sheet, budget.remaining())?;
        }
        let range = sheet_range(path, &mut workbook, &sheet)?;
        (
            range,
            matches!(*workbook, Sheets::Ods(_)),
            matches!(*workbook, Sheets::Xls(_)),
            matches!(*workbook, Sheets::Xlsb(_)),
        )
    };
    if is_xlsb
        && !*loaded
            .package_intact
            .get_or_init(|| xlsb::package_is_intact(path))
    {
        return Err(damaged_package(path));
    }
    if is_ods {
        let found;
        let corrections = if kept {
            loaded
                .corrections
                .get_or_init(|| ods_corrections(loaded.source(path), None))
        } else {
            found = ods_corrections(loaded.source(path), Some(&sheet));
            &found
        };
        ods::correct_cells(corrections, &sheet, &mut range).map_err(|value| {
            IqlebError::ReadFailed {
                path: path.display().to_string(),
                detail: Detail::ods_refused(format!(
                    "unsupported office:boolean-value {value:?} in sheet {sheet:?}"
                )),
            }
        })?;
    }
    if is_xlsb && loaded.normalized.is_some() {
        xlsb::restore_epoch_dates(&mut range);
    }
    if is_xls {
        let turn = &loaded.workbook;
        let index = read_once(turn, &loaded.xls_index, || xls::Index::open(path))?.as_ref();
        xls::restore_long_strings(path, &sheet, budget.remaining(), index, &mut range)?;
        xls::restore_epoch_dates(path, &sheet, index, &mut range)?;
    }

    if range.is_empty() || range.height() == 0 {
        return Err(IqlebError::EmptyInput {
            path: path.display().to_string(),
            detail: Detail::ours(Ours::SheetIsEmpty {
                sheet: sheet.clone(),
                errors_only: false,
            }),
        });
    }

    let width = range.width();
    let header_row = range.rows().next().unwrap_or_default();

    let header_times = TemporalColumn::of(header_row);
    let mut headers: Vec<String> = Vec::with_capacity(width.min(MAX_PREALLOCATED_COLUMNS));
    for i in 0..width {
        let name = header_row
            .get(i)
            .and_then(|cell| cell_to_string(cell, header_times))
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| format!("column_{}", i + 1));
        headers.push(name);
    }
    check_duplicate_columns(headers.iter().map(|s| s.as_str()))?;

    let mut kinds = vec![ColKind::Unknown; width];
    let mut out_of_range = vec![0u64; width];
    let mut truncated = vec![0u64; width];
    let mut temporal_columns = vec![TemporalColumn::new(); width];
    for (n, row) in range.rows().skip(1).enumerate() {
        if (n + 1).is_multiple_of(DISCOVERY_TICK) {
            cancellation.checkpoint(path, cancel::PLANNING)?;
        }
        for (i, kind) in kinds.iter_mut().enumerate() {
            if let Some(cell) = row.get(i) {
                *kind = kind.merge(kind_of(cell));
                temporal_columns[i].observe(cell);
                out_of_range[i] += u64::from(is_out_of_range_serial(cell));
                truncated[i] += u64::from(drops_fraction_digits(cell));
            }
        }
    }
    let ui_types: Vec<UiType> = kinds.iter().map(|k| k.to_ui()).collect();
    let note = Note::combine(
        [
            out_of_range_serials_note(&headers, &out_of_range),
            truncated_fractions_note(&headers, &truncated, &ui_types),
            sheet_chosen_note(path, &loaded.sheets, &sheet, selector),
        ]
        .into_iter()
        .flatten()
        .collect(),
    );

    let schema: SchemaRef = Arc::new(Schema::new(
        headers
            .iter()
            .zip(&ui_types)
            .map(|(name, ui)| Field::new(name, ui.arrow_type(), true))
            .collect::<Vec<_>>(),
    ));

    let range_rows = range.height() - 1;
    let data_rows = range_rows + trailing_rows(measured_rows, &range);
    let schema_for_iter = schema.clone();
    let workbook_path = path.to_path_buf();
    let mut offset = 0usize;
    let batches = std::iter::from_fn(move || {
        let _keep_legacy_memory_budget = (&memory_budget, &budget);
        if offset >= data_rows {
            return None;
        }
        let end = (offset + BATCH_SIZE).min(data_rows);
        let rows: Vec<&[Data]> = (offset..end)
            .map(|r| if r < range_rows { &range[r + 1] } else { &[] })
            .collect();
        offset = end;
        Some(
            build_batch(&schema_for_iter, &ui_types, &temporal_columns, &rows)
                .map_err(|error| with_workbook_path(error, &workbook_path)),
        )
    });

    Ok(BatchSource {
        schema,
        total_rows: Some(data_rows as u64),
        bytes_read: None,
        batches: Box::new(batches),
        note,
        metadata_stats: None,
    })
}

const MAX_SYNTHETIC_TRAILING_CELLS: u64 = 64 * 1024 * 1024;

fn trailing_rows(last_row: Option<u32>, range: &Range<Data>) -> usize {
    let (Some(last_row), Some((first_row, _))) = (last_row, range.start()) else {
        return 0;
    };
    let sheet_height = last_row.saturating_sub(first_row) as usize;
    let extra = sheet_height.saturating_sub(range.height());

    let max_rows = usize::try_from(MAX_SYNTHETIC_TRAILING_CELLS / range.width().max(1) as u64)
        .unwrap_or(usize::MAX);
    extra.min(max_rows.saturating_sub(range.height()))
}

#[cfg(test)]
mod damaged_package_tests;
#[cfg(test)]
mod damaged_wording_tests;

#[cfg(test)]
mod direction_read_error_tests;

#[cfg(test)]
mod ods_staging_shapes_tests;
#[cfg(test)]
mod ods_staging_tests;
#[cfg(test)]
mod open_file_limit_tests;

#[cfg(test)]
mod part_scan_depth_tests;

#[cfg(test)]
mod tests;
