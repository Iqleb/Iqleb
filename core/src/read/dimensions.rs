//! Workbook dimension and sheet-extent guards.

mod cell_ref;
mod entries;
mod fault;
mod limits;
mod ods;
mod ods_text;
mod relationships;
mod row_scan;
mod work_count;
mod workbook;

#[cfg(test)]
mod extent_ceiling;
#[cfg(test)]
mod legacy_span_ceiling;
#[cfg(test)]
mod tests;

use std::path::Path;

use cell_ref::{dimension_ref, parse_ref, reject_unaddressable_ref};
#[cfg(test)]
use limits::max_excel_cells;
use limits::DIMENSION_SCAN_BYTES;
use row_scan::scan_extent;

use crate::{IqlebError, SheetMeasure};

pub(crate) use super::guard::human_bytes;
pub(crate) use cell_ref::{attr, column_to_number, element_tags};
#[cfg(test)]
pub(crate) use entries::resolve_steps;
pub(crate) use entries::{
    part_exists, read_entry, read_entry_checked, read_part, resolve_part, resolve_parts,
};
pub(crate) use fault::PartFault;
pub(crate) use limits::{
    charge_ods, counted, group_digits, latin1_utf8_len, legacy_formula_size, legacy_span_size,
    ods_budget, reject_if_extent_oversized, reject_if_legacy_cells_oversized,
    reject_if_ods_load_oversized, reject_if_oversized, reject_if_text_cells_oversized,
    reject_if_xls_oversized, text_cell_size, text_width_size, utf16_utf8_len, Extent, OdsLoad,
    TextCell, XlsLoad, XlsTable, MAX_EXCEL_COLUMNS, MAX_EXCEL_ROWS, METADATA_SCAN_BYTES,
};
#[cfg(test)]
pub(crate) use limits::{
    LEGACY_BYTES_PER_CELL, XLS_BYTES_PER_CELL, XLS_FORMULA_BYTES, XLS_STRING_BYTES,
    XLS_TABLE_ENTRY_BYTES,
};
pub(crate) use limits::{ODS_CELL_BYTES, ODS_STRING_CELL_BYTES, XLS_TEXT_COPIES};
pub(crate) use ods::{check_ods_document, ods_content_ceiling};
pub(crate) use relationships::{checked_workbook_part, related_parts, RelatedParts};
pub(crate) use workbook::{
    all_sheet_parts, shared_sheet_part, shared_sheet_parts, workbook_part_reads,
    workbook_sheet_list, SheetParts,
};

pub(crate) fn check_declared_cells(
    path: &Path,
    sheet: &str,
    memory_budget: u64,
) -> Result<(), IqlebError> {
    let Some(dim) = declared_ref(path, sheet) else {
        return Ok(());
    };
    if let Some((rows, cols)) = parse_ref(&dim) {
        reject_if_oversized(
            path,
            sheet,
            rows.saturating_mul(cols),
            SheetMeasure::Declares,
            memory_budget,
        )?;
    }
    reject_unaddressable_ref(path, sheet, &dim)
}

pub(crate) fn check_measured_extent(
    path: &Path,
    sheet: &str,
    memory_budget: u64,
) -> Result<Option<u32>, IqlebError> {
    let Some((rows, columns)) = measured_extent(path, sheet) else {
        return Ok(None);
    };
    let cells = u64::from(rows).saturating_mul(u64::from(columns));
    reject_if_oversized(path, sheet, cells, SheetMeasure::Spans, memory_budget)?;
    Ok((rows > 0).then_some(rows))
}

fn measured_extent(path: &Path, sheet: &str) -> Option<(u32, u32)> {
    let mut archive = crate::shared_archive::open(path).ok()?;
    let part = shared_sheet_part(path, &mut archive, sheet).ok()??;
    let entry = archive.by_name(&resolve_part(&archive, &part)).ok()?;

    let (rows, columns) = scan_extent(entry);
    (rows > 0 && columns > 0).then_some((rows, columns))
}
fn declared_ref(path: &Path, sheet: &str) -> Option<String> {
    let mut archive = crate::shared_archive::open(path).ok()?;
    let part = shared_sheet_part(path, &mut archive, sheet).ok()??;

    let xml = read_entry(&mut archive, &part, DIMENSION_SCAN_BYTES)?;
    dimension_ref(&xml)
}
