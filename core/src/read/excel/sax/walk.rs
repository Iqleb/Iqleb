use std::io::BufRead;
use std::sync::atomic::AtomicU64;

use calamine::Data;
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

use super::super::super::dimensions::{MAX_EXCEL_COLUMNS, MAX_EXCEL_ROWS};
use super::super::shared_strings::SharedStrings;
use super::super::styles::Classification;
use super::errors::{parse_error, truncated_error};
use super::load::ConversionLoad;
use super::row::read_row_cells;
use super::window::{read_event, CellWindow};
use crate::IqlebError;

pub(super) const MAX_CELL_XML_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::read::excel) struct FormulaCounts {
    pub(in crate::read::excel) formulas: u64,
    pub(in crate::read::excel) unresolved: u64,
}

#[derive(Clone, Copy)]
pub(in crate::read::excel) struct RowBound<'a> {
    pub(in crate::read::excel) sheet: &'a str,
    pub(in crate::read::excel) text_bytes: usize,
    pub(in crate::read::excel) shared_text_bytes: u64,
    pub(in crate::read::excel) shared_file_len: u64,
    pub(in crate::read::excel) shared_charged: &'a AtomicU64,
    pub(in crate::read::excel) load: Option<&'a ConversionLoad>,
}

impl RowBound<'static> {
    #[cfg(test)]
    pub(in crate::read::excel) const UNBOUNDED: Self = RowBound {
        sheet: "",
        text_bytes: usize::MAX,
        shared_text_bytes: u64::MAX,
        shared_file_len: 0,
        shared_charged: &super::super::shared_strings::UNCOUNTED,
        load: None,
    };
}

pub(in crate::read::excel) struct WalkSummary {
    pub(in crate::read::excel) rows_emitted: u32,
    pub(in crate::read::excel) saw_error_cell: bool,
    pub(in crate::read::excel) formulas: Vec<FormulaCounts>,
}

pub(super) fn record_formula(formulas: &mut Vec<FormulaCounts>, col: usize, unresolved: bool) {
    if formulas.len() <= col {
        formulas.resize(
            (col + 1).min(MAX_EXCEL_COLUMNS as usize),
            FormulaCounts::default(),
        );
    }
    formulas[col].formulas += 1;
    formulas[col].unresolved += u64::from(unresolved);
}

pub(in crate::read::excel) fn walk_sheet<R: BufRead>(
    reader: R,
    part: &str,
    styles: &[Classification],
    shared: &SharedStrings,
    is_1904: bool,
    bound: RowBound,
    on_row: impl FnMut(&[Data]) -> Result<(), IqlebError>,
) -> Result<WalkSummary, IqlebError> {
    walk_sheet_bounded(
        reader,
        part,
        MAX_CELL_XML_BYTES,
        styles,
        shared,
        is_1904,
        bound,
        on_row,
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn walk_sheet_bounded<R: BufRead>(
    reader: R,
    part: &str,
    cell_budget: u64,
    styles: &[Classification],
    shared: &SharedStrings,
    is_1904: bool,
    bound: RowBound,
    mut on_row: impl FnMut(&[Data]) -> Result<(), IqlebError>,
) -> Result<WalkSummary, IqlebError> {
    let mut xml = Reader::from_reader(CellWindow::new(reader, cell_budget, part));
    let mut buf = Vec::new();
    let mut shared = shared.reader(
        bound.shared_charged,
        bound.shared_text_bytes,
        bound.shared_file_len,
    );
    let mut in_worksheet = false;
    let mut closed_worksheet = false;
    let mut in_sheet_data = false;
    let mut closed_sheet_data = false;
    let mut started = false;
    let mut last_row: u32 = 0;
    let mut previous_row: u32 = 0;
    let mut rows_emitted: u32 = 0;
    let mut saw_error_cell = false;
    let mut formulas: Vec<FormulaCounts> = Vec::new();

    loop {
        buf.clear();
        xml.get_mut().restart();
        match read_event(&mut xml, &mut buf)? {
            Event::Start(e) if e.local_name().as_ref() == "worksheet" => {
                in_worksheet = true;
            }
            Event::End(e) if e.local_name().as_ref() == "worksheet" && in_worksheet => {
                in_worksheet = false;
                closed_worksheet = true;
            }
            Event::Start(e) if in_worksheet && e.local_name().as_ref() == "sheetData" => {
                in_sheet_data = true;
            }
            Event::Empty(e) if in_worksheet && e.local_name().as_ref() == "sheetData" => {
                closed_sheet_data = true;
            }
            Event::End(e) if e.local_name().as_ref() == "sheetData" && in_sheet_data => {
                in_sheet_data = false;
                closed_sheet_data = true;
            }
            Event::Empty(e) if in_sheet_data && e.local_name().as_ref() == "row" => {
                if let Some(row_number) = row_number_of(&e, previous_row)? {
                    previous_row = row_number;
                    emit_row(
                        row_number,
                        &[],
                        false,
                        &mut started,
                        &mut last_row,
                        &mut rows_emitted,
                        &mut on_row,
                    )?;
                }
            }
            Event::Start(e) if in_sheet_data && e.local_name().as_ref() == "row" => {
                let row_number = row_number_of(&e, previous_row)?;
                let (cells, has_content) = read_row_cells(
                    &mut xml,
                    &mut buf,
                    row_number,
                    styles,
                    &mut shared,
                    is_1904,
                    bound,
                    &mut formulas,
                )?;
                if let Some(row_number) = row_number {
                    previous_row = row_number;
                    saw_error_cell = saw_error_cell
                        || (!started && cells.iter().any(|c| matches!(c, Data::Error(_))));
                    emit_row(
                        row_number,
                        &cells,
                        has_content,
                        &mut started,
                        &mut last_row,
                        &mut rows_emitted,
                        &mut on_row,
                    )?;
                }
            }
            Event::Eof
                if in_sheet_data || in_worksheet || !closed_worksheet || !closed_sheet_data =>
            {
                return Err(truncated_error());
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(WalkSummary {
        rows_emitted,
        saw_error_cell,
        formulas,
    })
}

pub(super) fn emit_row(
    row_number: u32,
    cells: &[Data],
    has_content: bool,
    started: &mut bool,
    last_row: &mut u32,
    rows_emitted: &mut u32,
    on_row: &mut impl FnMut(&[Data]) -> Result<(), IqlebError>,
) -> Result<(), IqlebError> {
    if !*started {
        if !cells
            .iter()
            .any(|c| !matches!(c, Data::Empty | Data::Error(_)))
        {
            return Ok(());
        }
        *started = true;
        on_row(cells)?;
        *rows_emitted += 1;
        *last_row = row_number;
        return Ok(());
    }
    if !has_content {
        return Ok(());
    }
    for _ in (*last_row + 1)..row_number {
        on_row(&[])?;
        *rows_emitted += 1;
    }
    on_row(cells)?;
    *rows_emitted += 1;
    *last_row = row_number;
    Ok(())
}

pub(super) fn row_number_of(tag: &BytesStart, previous: u32) -> Result<Option<u32>, IqlebError> {
    let row = match coordinate_attr(tag)? {
        Some(v) => v.parse::<u32>().ok(),
        None => Some(previous.saturating_add(1)),
    };
    Ok(row.filter(|&row| row > previous && row <= MAX_EXCEL_ROWS))
}

pub(super) fn parse_row_number(value: &str) -> Option<u32> {
    if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    value
        .parse::<u32>()
        .ok()
        .filter(|r| (1..=MAX_EXCEL_ROWS).contains(r))
}

pub(super) fn coordinate_attr(tag: &BytesStart) -> Result<Option<String>, IqlebError> {
    let mut coordinate = None;
    for attribute in tag.attributes() {
        let attribute = attribute.map_err(|_| parse_error("coordinate attributes"))?;
        if attribute.key.as_ref() == "r" {
            coordinate = Some(
                super::super::styles::decode_and_unescape(&attribute.value)
                    .ok_or_else(|| parse_error("coordinate attribute"))?,
            );
        }
    }
    Ok(coordinate)
}
