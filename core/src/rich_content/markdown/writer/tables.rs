use super::*;

impl<'a> MarkdownWriter<'a> {
    pub(super) fn write_table(&mut self, table: &SimpleTable, location: &str) -> Option<String> {
        let Some(first_row) = table.rows.first() else {
            self.warn_location(
                location.into(),
                "empty table",
                DiagnosticAction::Omitted,
                FidelityImpact::PartialContent,
                "A GFM table needs at least one row and was not serialized.",
                MarkdownReason::EmptyTable,
            );
            return None;
        };
        if first_row.cells.is_empty() {
            self.warn_location(
                location.into(),
                "empty table row",
                DiagnosticAction::Omitted,
                FidelityImpact::PartialContent,
                "A GFM table needs at least one column and was not serialized.",
                MarkdownReason::EmptyTableRow,
            );
            return None;
        }

        let mut output = String::new();
        for (row_index, row) in table.rows.iter().enumerate() {
            output.push('|');
            for (cell_index, cell) in row.cells.iter().enumerate() {
                let cell_location = format!("{location} row {row_index} cell {cell_index}");
                let content = self.write_table_cell(cell, &cell_location);
                output.push(' ');
                output.push_str(&content);
                output.push(' ');
                output.push('|');
            }
            output.push('\n');
            if row_index == 0 {
                output.push('|');
                for _ in &row.cells {
                    output.push_str(" --- |");
                }
                output.push('\n');
            }
        }
        output.pop();
        Some(output)
    }

    pub(super) fn write_table_cell(&mut self, cell: &TableCell, location: &str) -> String {
        if cell.paragraphs.is_empty() {
            self.warn_location(
                location.into(),
                "empty table cell",
                DiagnosticAction::Normalized,
                FidelityImpact::Minor,
                "An empty canonical table cell is serialized as an empty GFM cell.",
                MarkdownReason::EmptyTableCell,
            );
            return String::new();
        }
        if cell.paragraphs.len() > 1 {
            self.warn_location(
                location.into(),
                "multiple cell paragraphs",
                DiagnosticAction::Normalized,
                FidelityImpact::Minor,
                "GFM table cells hold one line; a cell's paragraphs were joined with a space.",
                MarkdownReason::MultipleCellParagraphs,
            );
        }
        let paragraphs: Vec<String> = cell
            .paragraphs
            .iter()
            .map(|paragraph| self.write_paragraph(paragraph, location, true))
            .filter(|text| !text.is_empty())
            .collect();
        paragraphs.join(" ")
    }
}
