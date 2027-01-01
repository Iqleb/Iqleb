//! Streaming XLSX reader orchestration.

use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicU64;
use std::sync::mpsc;
use std::sync::Arc;
use std::thread::JoinHandle;

use arrow::array::RecordBatch;
use arrow::datatypes::{Field, Schema, SchemaRef};
use calamine::Data;

use super::super::dimensions::{
    reject_if_extent_oversized, resolve_part, workbook_sheet_list, RelatedParts,
};
use super::super::guard::{
    check_zip_expansion, human_bytes, inflated_parts_ceiling, resolved_text_ceiling,
    MAX_EXCEL_XLSX_STREAMING_UNCOMPRESSED_BYTES, XLSX_PRICES,
};
use super::super::{BatchSource, BATCH_SIZE, DISCOVERY_TICK};
use super::cells::{
    build_batch, cell_to_string, drops_fraction_digits, is_out_of_range_serial, kind_of,
    out_of_range_serials_note, truncated_fractions_note, with_workbook_path, TemporalColumn,
};
use super::sax::{walk_sheet, ConversionLoad, FormulaCounts, RowBound, WalkSummary};
use super::shared_strings::SharedStrings;
use super::styles::Classification;
use super::workbook;
use crate::cancel::{self, ConversionCancellation};
use crate::convert::admission::MAX_BATCH_BYTES;
use crate::format::{Sheet, SheetSelector};
use crate::note::{listed, quoted};
use crate::types::{check_duplicate_columns, ColKind, UiType};
use crate::worker_fallback::{spawn_or_return, spooled, Batches, Emit};
use crate::{Detail, IqlebError, Note, NoteDetail, NoteKind, Ours};
use parts::{related_parts_of, shared_strings_of, styles_of};

const CHANNEL_DEPTH: usize = 4;
const MAX_BUFFERED_CELLS: usize = MAX_BATCH_BYTES / std::mem::size_of::<Data>();

mod parts;
#[cfg(test)]
mod scan_cancellation;

mod inflated;

#[cfg(test)]
mod inflated_tests;

#[cfg(test)]
mod spool_failure;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod vanished_file;

#[derive(Clone, Copy)]
struct Ceilings {
    shared_text: u64,
    part: u64,
    file_len: u64,
}

#[cfg(test)]
thread_local! {
    static TEST_CEILINGS: std::cell::Cell<Option<Ceilings>> = const { std::cell::Cell::new(None) };
}

impl Ceilings {
    fn of(path: &Path) -> Result<Self, IqlebError> {
        #[cfg(test)]
        if let Some(ceilings) = TEST_CEILINGS.with(std::cell::Cell::get) {
            return Ok(ceilings);
        }
        let file_len = std::fs::metadata(path)
            .map_err(|error| IqlebError::io(path, error))?
            .len();
        Ok(Ceilings {
            shared_text: resolved_text_ceiling(file_len),
            part: inflated_parts_ceiling(file_len),
            file_len,
        })
    }
}

fn check_package(path: &Path) -> Result<(), IqlebError> {
    check_zip_expansion(path, MAX_EXCEL_XLSX_STREAMING_UNCOMPRESSED_BYTES)
}

fn check_entry_names(path: &Path) -> Result<(), IqlebError> {
    let Ok(mut archive) = crate::shared_archive::open(path) else {
        return Ok(());
    };
    if matches!(
        crate::shared_archive::local_names_agree(&mut archive),
        Ok(false)
    ) {
        return Err(super::damaged_package(path));
    }
    Ok(())
}

#[cfg(test)]
pub(crate) static PACKAGE_CHECKS: std::sync::Mutex<Vec<std::path::PathBuf>> =
    std::sync::Mutex::new(Vec::new());

fn check_parts(path: &Path) -> Result<(), IqlebError> {
    let memo = crate::shared_archive::memo(path);
    if memo
        .as_ref()
        .is_some_and(|memo| memo.checked.get().is_some())
    {
        return Ok(());
    }
    #[cfg(test)]
    PACKAGE_CHECKS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(path.to_path_buf());
    check_package(path)
        .and_then(|()| check_entry_names(path))
        .and_then(|()| super::element_depth::check_package_depths(path))?;
    if let Some(memo) = memo {
        let _ = memo.checked.set(());
    }
    Ok(())
}

pub(super) fn sheets(path: &Path) -> Option<Result<Vec<Sheet>, IqlebError>> {
    if let Err(e) = check_parts(path) {
        return Some(Err(e));
    }
    let sheets = match workbook_sheet_list(path) {
        Ok(sheets) => sheets,
        Err(e) => return Some(Err(e)),
    };
    if sheets.is_empty() {
        return None;
    }
    let related = match related_parts_of(path) {
        Ok(related) => related,
        Err(e) => return Some(Err(e)),
    };
    if let Err(e) =
        Ceilings::of(path).and_then(|ceilings| inflated::check(path, &related, ceilings.part))
    {
        return Some(Err(e));
    }
    Some(Ok(sheets.to_vec()))
}

pub(super) fn open(
    path: &Path,
    selector: Option<&SheetSelector>,
    cancellation: &ConversionCancellation,
) -> Option<Result<BatchSource, IqlebError>> {
    if let Err(e) = check_parts(path) {
        return Some(Err(e));
    }
    let sheets = match workbook_sheet_list(path) {
        Ok(sheets) => sheets,
        Err(e) => return Some(Err(e)),
    };
    if sheets.is_empty() {
        return None;
    }
    let related = match related_parts_of(path) {
        Ok(related) => related,
        Err(e) => return Some(Err(e)),
    };
    if let Err(e) =
        Ceilings::of(path).and_then(|ceilings| inflated::check(path, &related, ceilings.part))
    {
        return Some(Err(e));
    }
    let sheet = match super::resolve_sheet(path, &sheets, selector) {
        Ok(s) => s,
        Err(e) => return Some(Err(e)),
    };
    let part = match workbook::part_for(path, &sheet) {
        Ok(part) => part?,
        Err(e) => return Some(Err(e)),
    };
    let chosen = super::sheet_chosen_note(path, &sheets, &sheet, selector);
    Some(
        open_resolved(path, &sheet, &part, &related, cancellation).map(|source| BatchSource {
            note: Note::combine(source.note.into_iter().chain(chosen).collect()),
            ..source
        }),
    )
}

pub(crate) fn walk_sheets(
    path: &Path,
    cancellation: &ConversionCancellation,
    mut on_row: impl FnMut(&str, u64, &[Data]),
) -> Result<(), IqlebError> {
    let related = related_parts_of(path)?;
    let styles_table = styles_of(path, &related.styles)?;
    let shared = shared_strings_of(path, &related.strings)?;
    for sheet in workbook_sheet_list(path)?.iter() {
        let part =
            workbook::part_for(path, &sheet.name)?.ok_or_else(|| super::damaged_package(path))?;
        let bound = RowBound {
            sheet: &sheet.name,
            text_bytes: batch_limit(),
            shared_text_bytes: u64::MAX,
            shared_file_len: 0,
            shared_charged: &AtomicU64::new(0),
            load: None,
        };
        let mut row = 0;
        let on_cells = |cells: &[Data]| {
            if row % DISCOVERY_TICK as u64 == 0 {
                cancellation.checkpoint(path, cancel::VERIFY)?;
            }
            on_row(&sheet.name, row, cells);
            row += 1;
            Ok(())
        };
        walk_part(
            path,
            &part,
            &styles_table,
            &shared,
            false,
            bound,
            u64::MAX,
            on_cells,
        )?;
        if row == 0 {
            return Err(super::damaged_package(path));
        }
    }
    Ok(())
}

fn open_resolved(
    path: &Path,
    sheet: &str,
    part: &str,
    related: &RelatedParts,
    cancellation: &ConversionCancellation,
) -> Result<BatchSource, IqlebError> {
    let workbook::WorkbookFlags {
        date1904: is_1904,
        full_calc_on_load,
    } = workbook::flags(path)?;
    let styles_table = styles_of(path, &related.styles)?;
    let shared = shared_strings_of(path, &related.strings)?;
    let load = ConversionLoad::new(path, XLSX_PRICES, conversion_limit());
    load.charge_table(shared.entries())?;

    let mut header_cells: Option<Vec<Data>> = None;
    let mut span: Option<(usize, usize)> = None;
    let mut rows_seen: u64 = 0;
    let mut kinds: Vec<ColKind> = Vec::new();
    let mut temporal_columns: Vec<TemporalColumn> = Vec::new();
    let mut out_of_range: Vec<u64> = Vec::new();
    let mut truncated: Vec<u64> = Vec::new();

    let ceilings = Ceilings::of(path)?;
    let memo = crate::shared_archive::memo(path);
    let first_pass_charge = AtomicU64::new(0);
    let bound = RowBound {
        sheet,
        text_bytes: batch_limit(),
        shared_text_bytes: ceilings.shared_text,
        shared_file_len: ceilings.file_len,
        shared_charged: memo
            .as_ref()
            .map_or(&first_pass_charge, |memo| &memo.resolved_text),
        load: Some(&load),
    };
    let summary: WalkSummary = walk_part(
        path,
        part,
        &styles_table,
        &shared,
        is_1904,
        bound,
        u64::MAX,
        |cells| {
            let is_header = header_cells.is_none();
            let counts = |c: &Data| match c {
                Data::Empty => false,
                Data::Error(_) => is_header,
                _ => true,
            };
            if let Some(first) = cells.iter().position(counts) {
                let last = cells.iter().rposition(counts).unwrap_or(first);
                span = Some(span.map_or((first, last), |(f, l)| (f.min(first), l.max(last))));
            }
            rows_seen += 1;
            if rows_seen.is_multiple_of(DISCOVERY_TICK as u64) {
                cancellation.checkpoint(path, cancel::PLANNING)?;
            }
            if let Some((first, last)) = span {
                let cells = rows_seen.saturating_mul((last - first + 1) as u64);
                reject_if_extent_oversized(path, sheet, cells, XLSX_PRICES.extent_ceiling)?;
            }
            if kinds.len() < cells.len() {
                kinds.resize(cells.len(), ColKind::Unknown);
                temporal_columns.resize(cells.len(), TemporalColumn::new());
                out_of_range.resize(cells.len(), 0);
                truncated.resize(cells.len(), 0);
            }
            match &header_cells {
                None => header_cells = Some(cells.to_vec()),
                Some(_) => {
                    for (i, cell) in cells.iter().enumerate() {
                        kinds[i] = kinds[i].merge(kind_of(cell));
                        temporal_columns[i].observe(cell);
                        out_of_range[i] += u64::from(is_out_of_range_serial(cell));
                        truncated[i] += u64::from(drops_fraction_digits(cell));
                    }
                }
            }
            Ok(())
        },
    )?;

    if summary.rows_emitted == 0 {
        return Err(IqlebError::EmptyInput {
            path: path.display().to_string(),
            detail: Detail::ours(Ours::SheetIsEmpty {
                sheet: sheet.to_string(),
                errors_only: summary.saw_error_cell,
            }),
        });
    }
    let header_cells = header_cells.expect("rows_emitted > 0 implies a header row was captured");
    let (first, last) = span.expect("rows_emitted > 0 implies a row with a value");
    let width = last - first + 1;
    kinds.resize(last + 1, ColKind::Unknown);
    temporal_columns.resize(last + 1, TemporalColumn::new());
    out_of_range.resize(last + 1, 0);
    truncated.resize(last + 1, 0);
    let kinds = kinds.split_off(first);
    let temporal_columns = temporal_columns.split_off(first);

    let header_times = TemporalColumn::of(&header_cells);
    let mut headers: Vec<String> = Vec::with_capacity(width.min(MAX_PREALLOCATED_ROWS));
    for i in first..=last {
        let name = header_cells
            .get(i)
            .and_then(|cell| cell_to_string(cell, header_times))
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| format!("column_{}", i - first + 1));
        headers.push(name);
    }
    check_duplicate_columns(headers.iter().map(|s| s.as_str()))?;

    let ui_types: Vec<UiType> = kinds.iter().map(|k| k.to_ui()).collect();
    let note = join_notes(
        join_notes(
            uncalculated_formulas_note(&summary.formulas, first, &headers, full_calc_on_load),
            out_of_range_serials_note(&headers, &out_of_range[first..]),
        ),
        truncated_fractions_note(&headers, &truncated[first..], &ui_types),
    );
    let schema: SchemaRef = Arc::new(Schema::new(
        headers
            .iter()
            .zip(&ui_types)
            .map(|(name, ui)| Field::new(name, ui.arrow_type(), true))
            .collect::<Vec<_>>(),
    ));
    let total_rows = u64::from(summary.rows_emitted - 1);

    #[cfg(test)]
    crate::read::text_parallel::after_first_pass();
    let second = SecondPass {
        path: path.to_path_buf(),
        part: part.to_string(),
        sheet: sheet.to_string(),
        schema: schema.clone(),
        styles_table,
        shared,
        is_1904,
        ui_types,
        temporal_columns,
        first,
        width,
        ceilings,
        load,
    };
    let (sender, receiver) = mpsc::sync_channel::<Result<RecordBatch, IqlebError>>(CHANNEL_DEPTH);
    let spawned = spawn_or_return(std::thread::Builder::new(), second, move |second| {
        let mut emit = |batch| Ok(sender.send(Ok(batch)).is_ok());
        if let Err(e) = second.run(&mut emit) {
            let _ = sender.send(Err(e));
        }
    });
    let batches: Batches = match spawned {
        Ok(worker) => Box::new(ReceiverIter {
            receiver: Some(receiver),
            worker: Some(worker),
        }),
        Err(second) => spooled(&schema, |emit| second.run(emit))?,
    };

    Ok(BatchSource {
        schema,
        total_rows: Some(total_rows),
        bytes_read: None,
        batches,
        note,
        metadata_stats: None,
    })
}

struct SecondPass {
    path: PathBuf,
    part: String,
    sheet: String,
    schema: SchemaRef,
    styles_table: Arc<Vec<Classification>>,
    shared: Arc<SharedStrings>,
    is_1904: bool,
    ui_types: Vec<UiType>,
    temporal_columns: Vec<TemporalColumn>,
    first: usize,
    width: usize,
    ceilings: Ceilings,
    load: ConversionLoad,
}

impl SecondPass {
    fn run(&self, emit: Emit) -> Result<(), IqlebError> {
        let ctx = SheetContext {
            styles_table: &self.styles_table,
            shared: &self.shared,
            is_1904: self.is_1904,
            schema: &self.schema,
            sheet: &self.sheet,
            ui_types: &self.ui_types,
            temporal_columns: &self.temporal_columns,
            first: self.first,
            width: self.width,
            ceilings: self.ceilings,
            load: &self.load,
        };
        pass2(&self.path, &self.part, &ctx, emit)
    }
}

fn batch_limit() -> usize {
    #[cfg(debug_assertions)]
    if let Some(limit) = std::env::var("IQLEB_XLSX_TEST_BATCH_LIMIT")
        .ok()
        .and_then(|limit| limit.parse().ok())
    {
        return limit;
    }
    MAX_BATCH_BYTES
}

fn conversion_limit() -> u64 {
    #[cfg(debug_assertions)]
    if let Some(limit) = std::env::var("IQLEB_XLSX_TEST_CONVERSION_LIMIT")
        .ok()
        .and_then(|limit| limit.parse().ok())
    {
        return limit;
    }
    XLSX_PRICES.conversion_ceiling
}

fn join_notes(first: Option<Note>, second: Option<Note>) -> Option<Note> {
    match (first, second) {
        (Some(mut first), Some(second)) => {
            first.text = format!("{}. {}", first.text, second.text);
            first.more.push(second.detail);
            first.more.extend(second.more);
            Some(first)
        }
        (first, second) => first.or(second),
    }
}

fn uncalculated_formulas_note(
    formulas: &[FormulaCounts],
    first: usize,
    headers: &[String],
    full_calc_on_load: bool,
) -> Option<Note> {
    let affected: Vec<(&String, u64)> = headers
        .iter()
        .enumerate()
        .filter_map(|(i, name)| {
            let counts = formulas.get(first + i)?;
            let count = if full_calc_on_load {
                counts.formulas
            } else {
                counts.unresolved
            };
            (count > 0).then_some((name, count))
        })
        .collect();
    let total: u64 = affected.iter().map(|(_, count)| count).sum();
    if total == 0 {
        return None;
    }
    let listed = listed(affected.iter().map(|(name, _)| quoted(name)), ", ");
    let (word, cells) = match (affected.len(), total) {
        (1, 1) => ("column", "1 formula cell was".to_string()),
        (1, n) => ("column", format!("{n} formula cells were")),
        (_, n) => ("columns", format!("{n} formula cells were")),
    };
    Some(Note::new(
        format!(
            "{word} {listed}: {cells} converted from stored results that may never have been calculated; open and save the workbook in a spreadsheet application to calculate them"
        ),
        NoteDetail {
            columns: affected.iter().map(|(name, _)| (*name).clone()).collect(),
            count: Some(total),
            ..NoteDetail::new(NoteKind::UncalculatedFormulas)
        },
    ))
}

struct SheetContext<'a> {
    styles_table: &'a [Classification],
    shared: &'a SharedStrings,
    is_1904: bool,
    schema: &'a SchemaRef,
    sheet: &'a str,
    ui_types: &'a [UiType],
    temporal_columns: &'a [TemporalColumn],
    first: usize,
    width: usize,
    ceilings: Ceilings,
    load: &'a ConversionLoad,
}

fn pass2(path: &Path, part: &str, ctx: &SheetContext, emit: Emit) -> Result<(), IqlebError> {
    let mut is_header = true;
    let batch_rows = BATCH_SIZE.min(MAX_BUFFERED_CELLS / ctx.width).max(1);
    let mut buffer: Vec<Vec<Data>> = Vec::with_capacity(batch_rows.min(MAX_PREALLOCATED_ROWS));
    let stopped = std::cell::Cell::new(false);
    let limit = batch_limit();
    let mut buffered_text = 0usize;
    let second_pass_charge = AtomicU64::new(0);
    let bound = RowBound {
        sheet: ctx.sheet,
        text_bytes: limit,
        shared_text_bytes: ctx.ceilings.shared_text,
        shared_file_len: ctx.ceilings.file_len,
        shared_charged: &second_pass_charge,
        load: Some(ctx.load),
    };

    let result = walk_part(
        path,
        part,
        ctx.styles_table,
        ctx.shared,
        ctx.is_1904,
        bound,
        ctx.ceilings.part,
        |cells| {
            if is_header {
                is_header = false;
                return Ok(());
            }
            let start = ctx.first.min(cells.len());
            let end = (ctx.first + ctx.width).min(cells.len());
            let row = &cells[start..end];
            buffered_text += row
                .iter()
                .map(|cell| match cell {
                    Data::String(text) | Data::DateTimeIso(text) => text.len(),
                    _ => 0,
                })
                .sum::<usize>();
            buffer.push(row.to_vec());
            if buffer.len() >= batch_rows || buffered_text >= limit / 2 {
                let batch = flush(ctx.schema, ctx.ui_types, ctx.temporal_columns, &buffer)?;
                buffer.clear();
                buffered_text = 0;
                if !emit(batch)? {
                    stopped.set(true);
                    return Err(downstream_gone());
                }
            }
            Ok(())
        },
    );

    if stopped.get() {
        return Ok(());
    }
    result?;
    if !buffer.is_empty() {
        let batch = flush(ctx.schema, ctx.ui_types, ctx.temporal_columns, &buffer)
            .map_err(|error| with_workbook_path(error, path))?;
        emit(batch)?;
    }
    Ok(())
}

fn flush(
    schema: &SchemaRef,
    ui_types: &[UiType],
    temporal_columns: &[TemporalColumn],
    rows: &[Vec<Data>],
) -> Result<RecordBatch, IqlebError> {
    let refs: Vec<&[Data]> = rows.iter().map(Vec::as_slice).collect();
    build_batch(schema, ui_types, temporal_columns, &refs)
}

fn downstream_gone() -> IqlebError {
    IqlebError::ReadFailed {
        path: String::new(),
        detail: Detail::read_interrupted("downstream consumer stopped"),
    }
}

#[allow(clippy::too_many_arguments)]
fn walk_part(
    path: &Path,
    part: &str,
    styles_table: &[Classification],
    shared: &SharedStrings,
    is_1904: bool,
    bound: RowBound,
    part_ceiling: u64,
    on_row: impl FnMut(&[Data]) -> Result<(), IqlebError>,
) -> Result<WalkSummary, IqlebError> {
    let mut archive = crate::shared_archive::open_archive(path)?;
    let entry = archive
        .by_name(&resolve_part(&archive, part))
        .map_err(|e| match e {
            zip::result::ZipError::FileNotFound => with_workbook_path(
                IqlebError::ReadFailed {
                    path: String::new(),
                    detail: crate::Detail::workbook_damaged(format!(
                        "worksheet part '{part}' not found in archive"
                    )),
                },
                path,
            ),
            e => IqlebError::read(path, e),
        })?;
    let declared = entry.size();
    if declared > part_ceiling {
        return Err(IqlebError::DecompressionBomb {
            path: path.display().to_string(),
            expanded: format!("a part ('{part}') of {}", human_bytes(declared)),
            limit: human_bytes(part_ceiling),
        });
    }
    walk_sheet(
        BufReader::new(entry),
        part,
        styles_table,
        shared,
        is_1904,
        bound,
        on_row,
    )
    .map_err(|err| match err {
        IqlebError::NeedsMemory {
            path: error_path,
            detail,
        } if error_path.is_empty() => IqlebError::NeedsMemory {
            path: path.display().to_string(),
            detail,
        },
        IqlebError::DecompressionBomb {
            path: error_path,
            expanded,
            limit,
        } if error_path.is_empty() => IqlebError::DecompressionBomb {
            path: path.display().to_string(),
            expanded,
            limit,
        },
        other => with_workbook_path(other, path),
    })
}

struct ReceiverIter {
    receiver: Option<mpsc::Receiver<Result<RecordBatch, IqlebError>>>,
    worker: Option<JoinHandle<()>>,
}

impl Iterator for ReceiverIter {
    type Item = Result<RecordBatch, IqlebError>;

    fn next(&mut self) -> Option<Self::Item> {
        let received = self.receiver.as_ref()?.recv();
        match received {
            Ok(item) => Some(item),
            Err(_) => {
                drop(self.receiver.take());
                if let Some(handle) = self.worker.take() {
                    if let Err(panic) = handle.join() {
                        std::panic::resume_unwind(panic);
                    }
                }
                None
            }
        }
    }
}

impl Drop for ReceiverIter {
    fn drop(&mut self) {
        drop(self.receiver.take());
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
pub(crate) use parts::{RELATED_RESOLUTIONS, STYLE_PARSES, TABLE_PARSES};

const MAX_PREALLOCATED_ROWS: usize = 64 * 1024;
