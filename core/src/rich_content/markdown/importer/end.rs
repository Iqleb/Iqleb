use super::*;

impl MarkdownImporter {
    pub(super) fn end(&mut self, tag: TagEnd, range: Range<usize>) {
        match tag {
            TagEnd::CodeBlock => {
                if let Some(FlowBlock::NormalizedCodeBlock(paragraph)) = &mut self.block {
                    paragraph.trim_final_newline();
                }
                self.flush_block();
            }
            TagEnd::Paragraph | TagEnd::Heading(_) => self.flush_block(),
            TagEnd::Item => {
                self.flush_block();
                self.list_item_depth = self.list_item_depth.saturating_sub(1);
            }
            TagEnd::TableCell => {
                if let Some(table) = &mut self.table {
                    if let Some(paragraph) = table.current_cell.take() {
                        table.current_row.push(TableCell {
                            paragraphs: vec![paragraph.finish()],
                        });
                    }
                }
            }
            TagEnd::TableRow | TagEnd::TableHead => {
                if let Some(table) = &mut self.table {
                    if let Some(paragraph) = table.current_cell.take() {
                        table.current_row.push(TableCell {
                            paragraphs: vec![paragraph.finish()],
                        });
                    }
                    table.rows.push(TableRow {
                        cells: std::mem::take(&mut table.current_row),
                    });
                }
            }
            TagEnd::Table => {
                if let Some(mut table) = self.table.take() {
                    let width = table
                        .rows
                        .iter()
                        .map(|row| row.cells.len())
                        .max()
                        .unwrap_or(0);
                    if table.rows.iter().any(|row| row.cells.len() != width) {
                        self.warn(
                            DiagnosticCode::UnsupportedContent,
                            "ragged table",
                            DiagnosticAction::Normalized,
                            FidelityImpact::Minor,
                            "Rows with missing cells were padded so the canonical table remains rectangular.",
                            MarkdownReason::RaggedTablePadded,
                            range,
                        );
                        for row in &mut table.rows {
                            row.cells.resize_with(width, || TableCell {
                                paragraphs: vec![Paragraph::default()],
                            });
                        }
                    }
                    let list_level = self.item_level();
                    self.push_block(
                        DocumentBlock::Table(SimpleTable {
                            header: true,
                            rows: table.rows,
                            list_level,
                            direction: Default::default(),
                        }),
                        (PreviewBlockKind::TableRow, None),
                    );
                }
            }
            TagEnd::Emphasis => {
                self.pop_inline(|context| matches!(context, InlineContext::Emphasis))
            }
            TagEnd::Strong => self.pop_inline(|context| matches!(context, InlineContext::Strong)),
            TagEnd::Strikethrough => {
                self.pop_inline(|context| matches!(context, InlineContext::Strikethrough))
            }
            TagEnd::Link => self.pop_inline(|context| matches!(context, InlineContext::Link(_))),
            TagEnd::Image => {}
            TagEnd::BlockQuote(_) => self.quote_depth = self.quote_depth.saturating_sub(1),
            TagEnd::HtmlBlock => {
                self.html.finish();
                self.flush_html_text(range.clone());
                if let Some(item) = self.html_item_list.take() {
                    self.block = Some(FlowBlock::Paragraph(
                        ParagraphBuilder::default().with_list(Some(item)),
                    ));
                    self.flush_block();
                }
            }
            TagEnd::List(_) => {
                self.lists.pop();
                if self.list_item_depth == 0 {
                    self.release_last_list_item();
                }
            }
            TagEnd::FootnoteDefinition
            | TagEnd::DefinitionList
            | TagEnd::DefinitionListTitle
            | TagEnd::DefinitionListDefinition
            | TagEnd::Superscript
            | TagEnd::Subscript
            | TagEnd::MetadataBlock(_) => {}
        }
        let _ = range;
    }
}
