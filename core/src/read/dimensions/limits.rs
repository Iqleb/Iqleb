use std::path::Path;

use crate::convert::admission::MAX_BATCH_BYTES;
use crate::read::guard::{human_bytes, human_bytes_ceil, Budget, Charge};
use crate::{Detail, IqlebError, Ours, SheetMeasure};

const BYTES_PER_CELL: u64 = 32;
pub(crate) const LEGACY_BYTES_PER_CELL: u64 = 96;
pub(crate) const XLS_BYTES_PER_CELL: u64 = 128;
pub(crate) const XLS_FORMULA_BYTES: u64 = 96;
pub(crate) const XLS_STRING_BYTES: u64 = 32;
pub(crate) const XLS_TEXT_COPIES: u64 = 4;
pub(crate) const XLS_TABLE_ENTRY_BYTES: u64 = 48;
const TEXT_COPIES: u64 = 3;
pub(crate) const ODS_CELL_BYTES: u64 = 96;
pub(crate) const ODS_STRING_CELL_BYTES: u64 = 64;
pub(crate) const ODS_FORMULA_BYTES: u64 = 64;
const WIDTH_WEIGHT: (u64, u64) = (3, 4);
const BATCH_ROW_MARGIN: u64 = 1024 * 1024;
const TEXT_CONVERSION_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Clone, Copy)]
pub(crate) enum TextCell {
    Shared,
    Inline,
    Table,
}

struct TextWeights {
    cell: u64,
    unit: u64,
    byte: u64,
    knee: u64,
    knee_unit: u64,
    knee_byte: u64,
}

const SHARED_TEXT: TextWeights = TextWeights {
    cell: 104,
    unit: 0,
    byte: 1,
    knee: 512,
    knee_unit: 1,
    knee_byte: 2,
};

const TABLE_TEXT: TextWeights = TextWeights {
    cell: 32,
    unit: 1,
    byte: 0,
    knee: 128,
    knee_unit: 1,
    knee_byte: 1,
};

const INLINE_TEXT: TextWeights = TextWeights {
    cell: 120,
    unit: 2,
    byte: 0,
    knee: 256,
    knee_unit: 2,
    knee_byte: 2,
};

#[derive(Clone, Copy, Default)]
pub(crate) struct XlsTable {
    pub(crate) entries: u64,
    pub(crate) bytes: u64,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct XlsLoad {
    pub(crate) cells: u64,
    pub(crate) formulas: u64,
    pub(crate) strings: u64,
    pub(crate) text: u64,
}

impl XlsLoad {
    pub(crate) fn plus(self, other: Self) -> Self {
        self.combine(other, u64::saturating_add)
    }

    pub(crate) fn minus(self, other: Self) -> Self {
        self.combine(other, u64::saturating_sub)
    }

    fn combine(self, other: Self, apply: fn(u64, u64) -> u64) -> Self {
        Self {
            cells: apply(self.cells, other.cells),
            formulas: apply(self.formulas, other.formulas),
            strings: apply(self.strings, other.strings),
            text: apply(self.text, other.text),
        }
    }

    pub(crate) fn size(self, table: XlsTable) -> u64 {
        self.cells
            .saturating_mul(XLS_BYTES_PER_CELL)
            .saturating_add(self.formulas.saturating_mul(XLS_FORMULA_BYTES))
            .saturating_add(self.strings.saturating_mul(XLS_STRING_BYTES))
            .saturating_add(self.text.saturating_mul(XLS_TEXT_COPIES))
            .saturating_add(table.bytes)
            .saturating_add(table.entries.saturating_mul(XLS_TABLE_ENTRY_BYTES))
    }
}

pub(crate) fn max_excel_cells(memory_budget: u64) -> u64 {
    memory_budget / BYTES_PER_CELL
}

#[derive(Default)]
pub(crate) struct Extent {
    rows: Option<(u32, u32)>,
    columns: Option<(u32, u32)>,
}

impl Extent {
    pub(crate) fn include(&mut self, row: u32, column: u32) {
        for (bounds, at) in [(&mut self.rows, row), (&mut self.columns, column)] {
            let (low, high) = bounds.get_or_insert((at, at));
            *low = (*low).min(at);
            *high = (*high).max(at);
        }
    }

    pub(crate) fn last_column(&self) -> Option<u32> {
        self.columns.map(|(_, high)| high)
    }

    pub(crate) fn width(&self) -> u64 {
        self.columns
            .map_or(0, |(low, high)| u64::from(high - low) + 1)
    }

    pub(crate) fn cells(&self) -> u64 {
        let span =
            |bounds: Option<(u32, u32)>| bounds.map_or(0, |(low, high)| u64::from(high - low) + 1);
        span(self.rows).saturating_mul(span(self.columns))
    }
}

pub(crate) const MAX_EXCEL_ROWS: u32 = 1_048_576;

pub(crate) const MAX_EXCEL_COLUMNS: u64 = 16_384;

pub(super) const DIMENSION_SCAN_BYTES: u64 = 64 * 1024;

pub(crate) const METADATA_SCAN_BYTES: u64 = 16 * 1024 * 1024;

pub(crate) fn reject_if_oversized(
    path: &Path,
    sheet: &str,
    cells: u64,
    verb: SheetMeasure,
    memory_budget: u64,
) -> Result<(), IqlebError> {
    reject_if_size_exceeds(
        path,
        sheet,
        cells,
        cells.saturating_mul(BYTES_PER_CELL),
        verb,
        memory_budget,
    )
}

#[derive(Clone, Copy, Default)]
pub(crate) struct OdsLoad {
    pub(crate) cells: u64,
    pub(crate) strings: u64,
    pub(crate) formulas: u64,
    pub(crate) text: u64,
}

impl OdsLoad {
    pub(crate) fn size(self) -> u64 {
        self.cells
            .saturating_mul(ODS_CELL_BYTES)
            .saturating_add(self.strings.saturating_mul(ODS_STRING_CELL_BYTES))
            .saturating_add(self.formulas.saturating_mul(ODS_FORMULA_BYTES))
            .saturating_add(self.text.saturating_mul(TEXT_COPIES))
    }
}

pub(crate) fn ods_budget(path: &Path, memory_budget: u64) -> Budget {
    Budget::new(path, memory_budget / BYTES_PER_CELL * BYTES_PER_CELL)
}

pub(crate) fn reject_if_ods_load_oversized(
    path: &Path,
    sheet: &str,
    load: OdsLoad,
    verb: SheetMeasure,
    memory_budget: u64,
) -> Result<(), IqlebError> {
    reject_if_size_exceeds(path, sheet, load.cells, load.size(), verb, memory_budget)
}

pub(crate) fn charge_ods(
    budget: &Budget,
    sheet: &str,
    cells: u64,
    size: u64,
    verb: SheetMeasure,
    memory_budget: u64,
) -> Result<Charge, IqlebError> {
    budget
        .reserve("OpenDocument spreadsheet", size)
        .map_err(|_| {
            sheet_too_big(
                budget.path(),
                sheet,
                cells,
                budget.used().saturating_add(size),
                verb,
                memory_budget,
            )
        })
}

pub(crate) fn reject_if_cell_exceeds_batch(
    path: &Path,
    sheet: &str,
    cells: u64,
    cell_bytes: u64,
) -> Result<(), IqlebError> {
    reject_if_size_exceeds(
        path,
        sheet,
        cells,
        cell_bytes.saturating_add(BATCH_ROW_MARGIN),
        SheetMeasure::Declares,
        MAX_BATCH_BYTES as u64,
    )
}

pub(crate) fn text_cell_size(kind: TextCell, units: u64, utf8_bytes: u64) -> u64 {
    let weights = match kind {
        TextCell::Shared => SHARED_TEXT,
        TextCell::Inline => INLINE_TEXT,
        TextCell::Table => TABLE_TEXT,
    };
    let ramped = units
        .saturating_mul(weights.knee_unit)
        .saturating_add(utf8_bytes.saturating_mul(weights.knee_byte))
        .saturating_mul(units.min(weights.knee))
        / weights.knee;
    weights
        .cell
        .saturating_add(units.saturating_mul(weights.unit))
        .saturating_add(utf8_bytes.saturating_mul(weights.byte))
        .saturating_add(ramped)
}

pub(crate) fn text_width_size(size: u64, cells: u64, width: u64) -> u64 {
    if cells == 0 {
        return 0;
    }
    let spread = u128::from(size)
        * u128::from(width.saturating_sub(1).min(cells))
        * u128::from(WIDTH_WEIGHT.0)
        / (u128::from(cells) * u128::from(WIDTH_WEIGHT.1));
    u64::try_from(spread).unwrap_or(u64::MAX)
}

pub(crate) fn reject_if_text_cells_oversized(
    path: &Path,
    sheet: &str,
    cells: u64,
    size: u64,
    memory_budget: u64,
) -> Result<(), IqlebError> {
    let size = if cells == 0 {
        size
    } else {
        size.saturating_add(TEXT_CONVERSION_BYTES)
    };
    reject_if_size_exceeds(path, sheet, cells, size, SheetMeasure::Spans, memory_budget)
}

pub(crate) fn legacy_span_size(cells: u64) -> u64 {
    cells.saturating_mul(LEGACY_BYTES_PER_CELL)
}

pub(crate) fn legacy_formula_size(formulas: u64, body_bytes: u64) -> u64 {
    formulas
        .saturating_mul(XLS_FORMULA_BYTES)
        .saturating_add(body_bytes.saturating_mul(XLS_TEXT_COPIES))
}

pub(crate) fn reject_if_legacy_cells_oversized(
    path: &Path,
    sheet: &str,
    cells: u64,
    kind_bytes: u64,
    memory_budget: u64,
) -> Result<(), IqlebError> {
    reject_if_size_exceeds(
        path,
        sheet,
        cells,
        legacy_span_size(cells).saturating_add(kind_bytes),
        SheetMeasure::Spans,
        memory_budget,
    )
}

pub(crate) fn reject_if_xls_oversized(
    path: &Path,
    sheet: &str,
    load: XlsLoad,
    table: XlsTable,
    memory_budget: u64,
) -> Result<(), IqlebError> {
    reject_if_size_exceeds(
        path,
        sheet,
        load.cells,
        load.size(table),
        SheetMeasure::Spans,
        memory_budget,
    )
}

fn reject_if_size_exceeds(
    path: &Path,
    sheet: &str,
    cells: u64,
    size: u64,
    verb: SheetMeasure,
    memory_budget: u64,
) -> Result<(), IqlebError> {
    if size > memory_budget / BYTES_PER_CELL * BYTES_PER_CELL {
        return Err(sheet_too_big(path, sheet, cells, size, verb, memory_budget));
    }
    Ok(())
}

fn sheet_too_big(
    path: &Path,
    sheet: &str,
    cells: u64,
    size: u64,
    verb: SheetMeasure,
    memory_budget: u64,
) -> IqlebError {
    IqlebError::NeedsMemory {
        path: path.display().to_string(),
        detail: Detail::ours(Ours::ExcelSheetTooBig {
            sheet: sheet.to_string(),
            verb,
            cells: group_digits(cells),
            size: human_bytes_ceil(size),
            limit: human_bytes(memory_budget),
        }),
    }
}

pub(crate) fn reject_if_extent_oversized(
    path: &Path,
    sheet: &str,
    cells: u64,
    ceiling_bytes: u64,
) -> Result<(), IqlebError> {
    let limit = max_excel_cells(ceiling_bytes);
    if cells > limit {
        return Err(IqlebError::NeedsMemory {
            path: path.display().to_string(),
            detail: Detail::ours(Ours::ExcelSheetExtentTooBig {
                sheet: sheet.to_string(),
                cells: group_digits(cells),
                limit: group_digits(limit),
            }),
        });
    }
    Ok(())
}

pub(crate) fn latin1_utf8_len(bytes: &[u8]) -> u64 {
    bytes.iter().map(|byte| 1 + u64::from(*byte >= 0x80)).sum()
}

pub(crate) fn utf16_utf8_len(bytes: &[u8]) -> u64 {
    char::decode_utf16(
        bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]])),
    )
    .map(|unit| unit.map_or(3, |character| character.len_utf8() as u64))
    .sum()
}

const MAX_GROUPED_DIGITS: usize = 32;

pub(crate) fn group_digits(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity((digits.len() + digits.len() / 3).min(MAX_GROUPED_DIGITS));
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

pub(crate) fn counted(n: u64, singular: &str) -> String {
    let plural = if n == 1 { "" } else { "s" };
    format!("{} {singular}{plural}", group_digits(n))
}
