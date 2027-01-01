use std::io::{Read, Seek};
use std::path::Path;

use calamine::{CellErrorType, DataRef, Xlsx};

use crate::read::dimensions::{reject_if_legacy_cells_oversized, Extent, XLS_TEXT_COPIES};
use crate::IqlebError;

#[cfg(test)]
thread_local! {
    static CHARGED_TEXT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

pub(super) fn check<R: Read + Seek>(
    path: &Path,
    workbook: &mut Xlsx<R>,
    sheet: &str,
    memory_budget: u64,
) -> Result<(), IqlebError> {
    let Ok(mut cells) = workbook.worksheet_cells_reader(sheet) else {
        return Ok(());
    };
    let mut extent = Extent::default();
    let mut stored = 0u64;
    let mut text = 0u64;
    while let Ok(Some(cell)) = cells.next_cell() {
        let (row, column) = cell.get_position();
        let (length, kept) = match cell.get_value() {
            DataRef::Empty => continue,
            DataRef::String(value) | DataRef::DateTimeIso(value) | DataRef::DurationIso(value) => {
                (value.len(), value.capacity())
            }
            DataRef::SharedString(value) => (value.len(), value.len()),
            DataRef::Error(CellErrorType::Other(value)) => (value.len(), value.capacity()),
            _ => (0, 0),
        };
        text += kept as u64 + length as u64 * (XLS_TEXT_COPIES - 1);
        extent.include(row, column);
        stored += 1;
    }
    #[cfg(test)]
    CHARGED_TEXT.set(text);
    reject_if_legacy_cells_oversized(path, sheet, extent.cells().max(stored), text, memory_budget)
}

#[cfg(test)]
mod tests;
