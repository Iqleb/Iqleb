use std::ops::Range;
use std::path::Path;

use super::Limits;
use crate::{Detail, IqlebError, Ours};

pub(super) struct Table {
    text: String,
    cells: Vec<Range<usize>>,
    columns: usize,
}

impl Table {
    pub(super) fn columns(&self) -> usize {
        self.columns
    }

    pub(super) fn rows(&self) -> usize {
        self.cells.len().checked_div(self.columns).unwrap_or(0)
    }

    pub(super) fn cell(&self, row: usize, column: usize) -> &str {
        &self.text[self.cells[row * self.columns + column].clone()]
    }
}

pub(super) fn read(
    values: &Path,
    output: &Path,
    limits: &Limits,
    used: &mut u64,
) -> Result<Table, IqlebError> {
    let refuse = |detail| IqlebError::WriteFailed {
        path: output.display().to_string(),
        detail: Detail::ours(detail),
    };
    let size = std::fs::metadata(values)
        .map_err(|e| IqlebError::write_foreign(output, e))?
        .len();
    *used += size;
    if *used > limits.text_bytes {
        return Err(refuse(Ours::TablePdfTextLimit {
            limit: crate::human_bytes(limits.text_bytes),
        }));
    }
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .from_path(values)
        .map_err(|e| IqlebError::write_foreign(output, e))?;
    let mut text = String::new();
    let mut records: Vec<Vec<Range<usize>>> = Vec::new();
    let mut columns = 0;
    for record in reader.records() {
        let record = record.map_err(|e| IqlebError::write_foreign(output, e))?;
        let mut cells = Vec::new();
        for (column, field) in record.iter().enumerate() {
            if field.chars().count() > limits.cell_chars {
                return Err(refuse(Ours::TablePdfCellLimit {
                    limit: crate::read::dimensions::group_digits(limits.cell_chars as u64),
                    row: records.len() + 1,
                    column: column + 1,
                }));
            }
            let start = text.len();
            text.push_str(field);
            cells.push(start..text.len());
        }
        columns = columns.max(cells.len());
        records.push(cells);
    }
    let end = text.len();
    let cells = records
        .into_iter()
        .flat_map(|row| {
            let missing = columns - row.len();
            row.into_iter()
                .chain(std::iter::repeat_n(end..end, missing))
        })
        .collect();
    Ok(Table {
        text,
        cells,
        columns,
    })
}
