use html5ever::local_name;

use super::super::{DocumentBlock, Paragraph, SimpleTable, TableCell, TableRow};
use super::build::{BuildError, Builder, Context, Sink};
use super::dom::{Element, NodeId};
use super::limits::{LAST_LIST_LEVEL, MAX_COLUMN_SPAN, MAX_TABLE_CELLS};

#[derive(Default)]
pub(super) struct TableState {
    rows: Vec<Vec<TableCell>>,
    footer: Vec<Vec<TableCell>>,
    row: Option<Vec<TableCell>>,
    pending: Vec<usize>,
    created: usize,
}

fn empty_cell() -> TableCell {
    TableCell {
        paragraphs: vec![Paragraph::default()],
    }
}

fn span(element: &Element, name: &html5ever::LocalName) -> usize {
    element
        .attribute(name)
        .and_then(|value| value.trim().parse::<usize>().ok())
        .map_or(1, |value| value.clamp(1, MAX_COLUMN_SPAN))
}

impl TableState {
    fn fill_pending(&mut self) {
        let Some(row) = self.row.as_mut() else {
            return;
        };
        while self
            .pending
            .get(row.len())
            .is_some_and(|remaining| *remaining > 0)
        {
            self.pending[row.len()] -= 1;
            row.push(empty_cell());
            self.created += 1;
        }
    }

    fn start_row(&mut self) {
        self.end_row();
        self.row = Some(Vec::new());
    }

    fn end_row(&mut self) {
        if self.row.is_none() {
            return;
        }
        self.fill_pending();
        if let Some(row) = self.row.take().filter(|row| !row.is_empty()) {
            self.rows.push(row);
        }
    }

    fn place(&mut self, cell: TableCell, columns: usize, rows: usize) {
        self.row.get_or_insert_with(Vec::new);
        self.fill_pending();
        let row = self.row.as_mut().expect("the row was just opened");
        let start = row.len();
        row.push(cell);
        for _ in 1..columns {
            row.push(empty_cell());
        }
        self.created += columns;
        if rows > 1 {
            while self.pending.len() < start + columns {
                self.pending.push(0);
            }
            for remaining in &mut self.pending[start..start + columns] {
                *remaining = rows - 1;
            }
        }
    }

    fn take_created(&mut self) -> usize {
        std::mem::take(&mut self.created)
    }

    fn finish(mut self) -> Result<Option<(SimpleTable, usize)>, BuildError> {
        self.end_row();
        self.rows.append(&mut self.footer);
        let Some(width) = self.rows.iter().map(Vec::len).max() else {
            return Ok(None);
        };
        let total = self.rows.len().saturating_mul(width);
        if total > MAX_TABLE_CELLS {
            return Err(limit_error());
        }
        let existing: usize = self.rows.iter().map(Vec::len).sum();
        let rows = self
            .rows
            .into_iter()
            .map(|mut cells| {
                while cells.len() < width {
                    cells.push(empty_cell());
                }
                TableRow { cells }
            })
            .collect();
        Ok(Some((
            SimpleTable {
                rows,
                ..SimpleTable::default()
            },
            total - existing,
        )))
    }
}

fn limit_error() -> BuildError {
    BuildError::Limit {
        resource: "table cells",
        limit: MAX_TABLE_CELLS,
    }
}

impl Builder<'_> {
    pub(super) fn table(
        &mut self,
        id: NodeId,
        context: &Context,
        depth: usize,
    ) -> Result<(), BuildError> {
        if self.table.is_some() || self.flatten_depth > 0 {
            self.findings.nested_tables += 1;
            self.flatten_depth += 1;
            let result = self.children(id, context, depth);
            self.flatten_depth -= 1;
            return result;
        }
        self.flush();
        self.table = Some(TableState::default());
        let walked = self.children(id, context, depth);
        let state = self.table.take();
        walked?;
        let finished = match state {
            Some(state) => state.finish()?,
            None => None,
        };
        if let Some((mut table, padded)) = finished {
            self.account_cells(padded)?;
            if self.item_depth > 0 {
                let level = self.lists.len().saturating_sub(1).min(LAST_LIST_LEVEL);
                table.list_level = Some(level as u8);
            }
            if let Some(Sink::Blocks(blocks)) = self.sinks.last_mut() {
                blocks.push(DocumentBlock::Table(table));
            }
        }
        Ok(())
    }

    pub(super) fn caption(
        &mut self,
        id: NodeId,
        context: &Context,
        depth: usize,
    ) -> Result<(), BuildError> {
        let saved = self.table.take();
        let result = self.block(id, context, depth);
        self.table = saved;
        result
    }

    pub(super) fn table_footer(
        &mut self,
        id: NodeId,
        context: &Context,
        depth: usize,
    ) -> Result<(), BuildError> {
        let (start, pending) = self.table.as_mut().map_or_else(Default::default, |table| {
            (table.rows.len(), std::mem::take(&mut table.pending))
        });
        let result = self.children(id, context, depth);
        if let Some(table) = &mut self.table {
            table.footer.extend(table.rows.drain(start..));
            table.pending = pending;
        }
        result
    }

    pub(super) fn row(
        &mut self,
        id: NodeId,
        context: &Context,
        depth: usize,
    ) -> Result<(), BuildError> {
        if self.flatten_depth > 0 {
            return self.block(id, context, depth);
        }
        if let Some(table) = &mut self.table {
            table.start_row();
        }
        let result = self.children(id, context, depth);
        if let Some(table) = &mut self.table {
            table.end_row();
        }
        result?;
        self.account_table()
    }

    pub(super) fn cell(
        &mut self,
        id: NodeId,
        element: &Element,
        context: &Context,
        depth: usize,
    ) -> Result<(), BuildError> {
        let mut inner = context.clone();
        inner.bold |= element.is_html(&local_name!("th"));
        if self.flatten_depth > 0 || self.table.is_none() {
            let result = self.children(id, &inner, depth);
            self.text(" ", &inner);
            return result;
        }
        let columns = span(element, &local_name!("colspan"));
        let rows = span(element, &local_name!("rowspan"));
        self.sinks.push(Sink::Cell(Vec::new()));
        self.cell_depth += 1;
        let walked = self.children(id, &inner, depth);
        self.flush();
        self.cell_depth -= 1;
        let Some(Sink::Cell(mut paragraphs)) = self.sinks.pop() else {
            unreachable!("the cell sink was pushed above");
        };
        walked?;
        if paragraphs.is_empty() {
            paragraphs.push(Paragraph::default());
        }
        if columns > 1 || rows > 1 {
            self.findings.merged_cells += 1;
        }
        if let Some(table) = &mut self.table {
            table.place(TableCell { paragraphs }, columns, rows);
        }
        self.account_table()?;
        Ok(())
    }
}

impl Builder<'_> {
    fn account_table(&mut self) -> Result<(), BuildError> {
        let created = self.table.as_mut().map_or(0, TableState::take_created);
        self.account_cells(created)
    }
}
