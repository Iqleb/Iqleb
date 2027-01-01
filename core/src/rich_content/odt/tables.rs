use super::super::table_copies::cell_bytes;
use super::super::{DocumentBlock, Paragraph, SimpleTable, TableCell, TableRow};
use super::body::{within_model_limit, Converter};
use super::omission::Omission;
use super::xml::Attributes;
use crate::document_security::SafetyError;

const MAX_REPEAT: usize = 256;
const STAGE: &str = "odt-content";

#[cfg(test)]
thread_local! {
    static CELLS_BUILT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn count_built(_cells: usize) {
    #[cfg(test)]
    CELLS_BUILT.with(|built| built.set(built.get() + _cells));
}

#[derive(Default)]
pub(super) struct TableState {
    pub(super) nested: bool,
    pub(super) list_level: Option<u8>,
    rows: Vec<TableRow>,
    built_cells: u64,
    row: Vec<TableCell>,
    row_repeat: usize,
    cell: Option<CellState>,
}

struct CellState {
    paragraphs: Vec<Paragraph>,
    repeat: usize,
}

fn count(values: &Attributes, name: &str) -> usize {
    values
        .get(name)
        .and_then(|value| value.trim().parse::<usize>().ok())
        .unwrap_or(1)
        .max(1)
}

impl Converter<'_> {
    fn outer(&mut self) -> Option<&mut TableState> {
        let base = self.sinks.last()?.tables_base;
        self.tables.get_mut(base)
    }

    pub(super) fn in_cell(&self) -> bool {
        self.sinks
            .last()
            .and_then(|sink| self.tables.get(sink.tables_base))
            .is_some_and(|table| table.cell.is_some())
    }

    pub(super) fn push_paragraph(&mut self, paragraph: Paragraph) {
        match self.outer().and_then(|table| table.cell.as_mut()) {
            Some(cell) => cell.paragraphs.push(paragraph),
            None => self.push_block(DocumentBlock::Paragraph(paragraph)),
        }
    }

    pub(super) fn start_table(&mut self) {
        let base = self.sinks.last().map_or(0, |sink| sink.tables_base);
        let nested = self.tables.len() > base;
        if nested {
            self.counts.record(Omission::NestedTable);
        }
        let list_level = (!nested).then(|| self.current_list_level()).flatten();
        self.tables.push(TableState {
            nested,
            list_level,
            ..TableState::default()
        });
    }

    pub(super) fn start_row(&mut self, values: &Attributes) {
        let repeat = count(values, "table:number-rows-repeated");
        if let Some(table) = self.tables.last_mut().filter(|table| !table.nested) {
            table.row.clear();
            table.row_repeat = repeat;
        }
    }

    pub(super) fn start_cell(&mut self, values: &Attributes) {
        let columns = count(values, "table:number-columns-spanned");
        let rows = count(values, "table:number-rows-spanned");
        let repeat = count(values, "table:number-columns-repeated");
        if self.tables.last().is_none_or(|table| table.nested) {
            return;
        }
        if columns > 1 || rows > 1 {
            self.counts.record(Omission::TableSpan);
        }
        if let Some(table) = self.tables.last_mut() {
            table.cell = Some(CellState {
                paragraphs: Vec::new(),
                repeat,
            });
        }
    }

    pub(super) fn end_cell(&mut self) -> Result<(), SafetyError> {
        let Some(table) = self.tables.last_mut().filter(|table| !table.nested) else {
            return Ok(());
        };
        let Some(mut cell) = table.cell.take() else {
            return Ok(());
        };
        if cell.paragraphs.is_empty() {
            cell.paragraphs.push(Paragraph::default());
        }
        let has_text = cell
            .paragraphs
            .iter()
            .any(|paragraph| paragraph.runs.iter().any(|run| !run.text.is_empty()));
        let copies = cell.repeat.min(MAX_REPEAT);
        let built = TableCell {
            paragraphs: cell.paragraphs,
        };
        let cells = table.built_cells + (table.row.len() + copies) as u64;
        within_model_limit(self.nodes.saturating_add(cells * 2))?;
        self.copies.charge(STAGE, cell_bytes(&built), copies - 1)?;
        table
            .row
            .extend(std::iter::repeat_n(built, copies.min(MAX_REPEAT)));
        count_built(copies);
        if cell.repeat > MAX_REPEAT && has_text {
            self.counts.record(Omission::TableRepeat);
        }
        Ok(())
    }

    pub(super) fn end_row(&mut self) -> Result<(), SafetyError> {
        let Some(table) = self.tables.last_mut().filter(|table| !table.nested) else {
            return Ok(());
        };
        if table.row.is_empty() {
            return Ok(());
        }
        let row = TableRow {
            cells: std::mem::take(&mut table.row),
        };
        let repeat = table.row_repeat.max(1);
        let copies = repeat.min(MAX_REPEAT);
        let has_text = row.cells.iter().any(|cell| {
            cell.paragraphs
                .iter()
                .any(|paragraph| paragraph.runs.iter().any(|run| !run.text.is_empty()))
        });
        table.built_cells += (row.cells.len() * copies) as u64;
        within_model_limit(self.nodes.saturating_add(table.built_cells * 2))?;
        let bytes = row.cells.iter().map(cell_bytes).sum();
        self.copies.charge(STAGE, bytes, copies - 1)?;
        count_built(row.cells.len() * (copies - 1));
        table
            .rows
            .extend(std::iter::repeat_n(row, copies.min(MAX_REPEAT)));
        if repeat > MAX_REPEAT && has_text {
            self.counts.record(Omission::TableRepeat);
        }
        Ok(())
    }

    pub(super) fn end_table(&mut self) -> Result<(), SafetyError> {
        let Some(mut table) = self.tables.pop() else {
            return Ok(());
        };
        if table.nested {
            return Ok(());
        }
        let width = table
            .rows
            .iter()
            .map(|row| row.cells.len())
            .max()
            .unwrap_or(0);
        if width == 0 {
            return Ok(());
        }
        self.add_nodes((table.rows.len() as u64).saturating_mul(width as u64 * 2))?;
        for row in &mut table.rows {
            count_built(width - row.cells.len());
            while row.cells.len() < width {
                row.cells.push(TableCell {
                    paragraphs: vec![Paragraph::default()],
                });
            }
        }
        let block = DocumentBlock::Table(SimpleTable {
            rows: table.rows,
            list_level: table.list_level,
            ..SimpleTable::default()
        });
        self.push_block(block);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
