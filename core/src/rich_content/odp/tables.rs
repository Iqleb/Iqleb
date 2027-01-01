use std::mem::size_of;

use super::super::table_copies::cell_bytes;
use super::super::{
    CellSpan, Paragraph, SimpleTable, TableCell, TableDetail, TableRow, MAX_TABLE_EXTENT_EMU,
    MAX_TABLE_SPANS,
};
use super::reader::Reader;
use super::styles::StyleProps;
use super::tree::Node;
use crate::document_security::SafetyError;

const MAX_TABLE_COLUMNS: usize = 256;
const MAX_TABLE_ROWS: usize = 4_096;
const MAX_TABLE_CELLS: usize = 100_000;

#[cfg(test)]
mod column_tests;

type GridRow = (
    Vec<TableCell>,
    Vec<Option<crate::rich_content::RgbColor>>,
    Option<i64>,
    Vec<(usize, usize, usize)>,
);

const MAX_SPAN: usize = 256;
const STAGE: &str = "odp-model";
const EMPTY_CELL_BYTES: u64 =
    (size_of::<TableCell>() + size_of::<Option<crate::rich_content::RgbColor>>()) as u64;

fn repeated(node: &Node, name: &str) -> usize {
    node.attr(name)
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|count| *count > 0)
        .unwrap_or(1)
}

fn rows<'a>(table: &'a Node, output: &mut Vec<&'a Node>) {
    for child in table.elements() {
        match child.name.as_str() {
            "table:table-row" => output.push(child),
            "table:table-header-rows" | "table:table-rows" | "table:table-row-group" => {
                rows(child, output)
            }
            _ => {}
        }
    }
}

fn columns(table: &Node, output: &mut Vec<Option<i64>>, styles: &super::styles::Styles) {
    for child in table.elements() {
        match child.name.as_str() {
            "table:table-column" => {
                let width = styles
                    .resolve("table-column", child.attr("table:style-name"))
                    .column_width;
                let count = repeated(child, "table:number-columns-repeated");
                output.extend(std::iter::repeat_n(width, count.min(MAX_TABLE_COLUMNS)));
                output.truncate(MAX_TABLE_COLUMNS);
            }
            "table:table-columns" | "table:table-header-columns" | "table:table-column-group" => {
                columns(child, output, styles)
            }
            _ => {}
        }
    }
}

impl Reader<'_> {
    pub(super) fn table(
        &mut self,
        node: &Node,
        width: i64,
        height: i64,
    ) -> Result<(SimpleTable, TableDetail), SafetyError> {
        let mut widths = Vec::new();
        columns(node, &mut widths, &self.styles);
        let mut row_nodes = Vec::new();
        rows(node, &mut row_nodes);
        let mut grid: Vec<GridRow> = Vec::new();
        let mut total_cells = 0usize;
        for row in row_nodes {
            let row_props = self
                .styles
                .resolve("table-row", row.attr("table:style-name"));
            let times = repeated(row, "table:number-rows-repeated");
            let mut cells = Vec::new();
            let mut fills = Vec::new();
            let mut row_spans = Vec::new();
            let mut row_bytes = 0usize;
            for cell in row.elements().filter(|cell| {
                cell.name == "table:table-cell" || cell.name == "table:covered-table-cell"
            }) {
                let count = repeated(cell, "table:number-columns-repeated");
                let held = self.package.held;
                let (built, fill) = self.cell(cell, row.attr("table:default-cell-style-name"))?;
                let bytes = size_of::<TableCell>() + (self.package.held - held) as usize;
                if cells.len().saturating_add(count) > MAX_TABLE_COLUMNS && cell.has_text() {
                    return Err(SafetyError::limit(
                        "odp-model",
                        "table columns",
                        cells.len().saturating_add(count) as u64,
                        MAX_TABLE_COLUMNS as u64,
                    ));
                }
                let columns_spanned = repeated(cell, "table:number-columns-spanned");
                let rows_spanned = repeated(cell, "table:number-rows-spanned");
                if count == 1 && times == 1 && columns_spanned.max(rows_spanned) > 1 {
                    row_spans.push((
                        cells.len(),
                        rows_spanned.min(MAX_SPAN),
                        columns_spanned.min(MAX_SPAN),
                    ));
                }
                let copies = count.min(MAX_TABLE_COLUMNS.saturating_sub(cells.len()));
                self.copies
                    .charge(STAGE, cell_bytes(&built), copies.saturating_sub(1))?;
                self.hold(bytes.saturating_mul(copies.saturating_sub(1)))?;
                row_bytes = row_bytes.saturating_add(bytes.saturating_mul(copies));
                cells.extend(std::iter::repeat_n(built, copies.min(MAX_TABLE_COLUMNS)));
                fills.extend(std::iter::repeat_n(fill, copies.min(MAX_TABLE_COLUMNS)));
            }
            if times > 1 && cells.iter().all(|cell| cell.paragraphs.is_empty()) {
                continue;
            }
            total_cells = total_cells.saturating_add(times.saturating_mul(cells.len()));
            if times > MAX_TABLE_ROWS - grid.len() || total_cells > MAX_TABLE_CELLS {
                return Err(SafetyError::limit(
                    "odp-model",
                    "table cells",
                    total_cells as u64,
                    MAX_TABLE_CELLS as u64,
                ));
            }
            self.copies
                .charge(STAGE, cells.iter().map(cell_bytes).sum(), times - 1)?;
            self.hold(row_bytes.saturating_mul(times - 1))?;
            grid.extend(std::iter::repeat_n(
                (cells, fills, row_props.row_height, row_spans),
                times.min(MAX_TABLE_ROWS),
            ));
        }
        let column_count = grid
            .iter()
            .map(|(cells, ..)| cells.len())
            .chain(std::iter::once(widths.len().min(MAX_TABLE_COLUMNS)))
            .max()
            .unwrap_or(0);
        let padding = grid
            .iter()
            .map(|(cells, ..)| column_count - cells.len())
            .sum();
        self.copies.charge(STAGE, EMPTY_CELL_BYTES, padding)?;
        let default_width = width / i64::try_from(column_count.max(1)).unwrap_or(1);
        let default_height = height / i64::try_from(grid.len().max(1)).unwrap_or(1);
        let extent = |value: i64| value.clamp(0, MAX_TABLE_EXTENT_EMU);
        let mut detail = TableDetail::default();
        for index in 0..column_count {
            let width = widths
                .get(index)
                .copied()
                .flatten()
                .unwrap_or(default_width);
            detail.column_widths_emu.push(extent(width));
        }
        let row_total = grid.len();
        let mut table_rows = Vec::new();
        for (row_index, (mut cells, mut fills, row_height, row_spans)) in
            grid.into_iter().enumerate()
        {
            for (column, rows, columns) in row_spans {
                let span = CellSpan {
                    row: row_index,
                    column,
                    rows: rows.min(row_total - row_index),
                    columns: columns.min(column_count - column),
                };
                if span.rows * span.columns > 1
                    && detail.spans.len() < MAX_TABLE_SPANS
                    && detail.spans.iter().all(|other| !span.overlaps(other))
                {
                    detail.spans.push(span);
                }
            }
            while cells.len() < column_count {
                cells.push(TableCell::default());
            }
            while fills.len() < column_count {
                fills.push(None);
            }
            detail
                .row_heights_emu
                .push(extent(row_height.unwrap_or(default_height)));
            detail.cell_fills.push(fills);
            table_rows.push(TableRow { cells });
        }
        Ok((
            SimpleTable {
                rows: table_rows,
                ..SimpleTable::default()
            },
            detail,
        ))
    }

    fn cell(
        &mut self,
        cell: &Node,
        default_style: Option<&str>,
    ) -> Result<(TableCell, Option<crate::rich_content::RgbColor>), SafetyError> {
        if cell.name == "table:covered-table-cell" {
            return Ok((TableCell::default(), None));
        }
        let cell_props = self.styles.resolve(
            "table-cell",
            cell.attr("table:style-name").or(default_style),
        );
        let fill = match cell_props.fill.as_deref() {
            Some("solid") => cell_props.fill_color,
            None | Some("none") => None,
            Some(_) => {
                self.note(
                    "table cell fill",
                    "a table cell holds a plain colour only, so the cell has no fill",
                );
                None
            }
        };
        let mut base = StyleProps::default();
        base.merge(&self.styles.defaults("graphic"));
        base.merge(&cell_props);
        let paragraphs = self
            .paragraphs(cell, &base)?
            .into_iter()
            .map(|slide: super::super::SlideParagraph| -> Paragraph { slide.paragraph })
            .collect();
        Ok((TableCell { paragraphs }, fill))
    }
}

#[cfg(test)]
mod tests;
