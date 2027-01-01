use super::*;

pub(super) struct MarkdownWriter<'a> {
    document: &'a Document,
    plain_text_source: bool,
    output: String,
    diagnostics: Vec<Diagnostic>,
    diagnostic_limit_exceeded: bool,
    open_list_items: Vec<OpenListItem>,
}

#[derive(Clone)]
pub(super) struct OpenListItem {
    level: u8,
    indent: usize,
    content_indent: usize,
    continuation: String,
    number: Option<u32>,
    delimiter: char,
    blank: bool,
}

impl<'a> MarkdownWriter<'a> {
    pub(super) fn new(document: &'a Document, plain_text_source: bool) -> Self {
        Self {
            document,
            plain_text_source,
            output: String::new(),
            diagnostics: document.diagnostics.clone(),
            diagnostic_limit_exceeded: false,
            open_list_items: Vec::new(),
        }
    }

    pub(super) fn finish(mut self) -> Result<MarkdownWriteReport, MarkdownWriteError> {
        if !metadata_is_empty(&self.document.metadata) {
            self.warn_document(
                "metadata",
                DiagnosticAction::Omitted,
                FidelityImpact::PartialContent,
                "Markdown metadata is outside the declared subset and was not serialized.",
                MarkdownReason::MetadataNotWritten,
            );
        }
        if !self.document.media.is_empty() {
            self.warn_document(
                "local media catalog",
                DiagnosticAction::Omitted,
                FidelityImpact::PartialContent,
                "Markdown output does not expose local media catalogs; image blocks are diagnosed individually.",
                MarkdownReason::MediaCatalogNotWritten,
            );
        }
        if !self.document.header_footers.is_empty() {
            self.warn_document(
                "headers and footers",
                DiagnosticAction::Omitted,
                FidelityImpact::PartialContent,
                "Markdown has no portable header/footer representation in the declared subset.",
                MarkdownReason::HeadersFootersNotWritten,
            );
        }
        if !self.document.pages.is_empty() {
            self.warn_document(
                "fixed pages",
                DiagnosticAction::Omitted,
                FidelityImpact::PartialContent,
                "Fixed-page geometry is outside the reflowable Markdown subset.",
                MarkdownReason::FixedPagesNotWritten,
            );
        }

        for (section_index, section) in self.document.sections.iter().enumerate() {
            if section_index > 0 {
                self.warn_location(
                    format!("document section {section_index}"),
                    "section boundary",
                    DiagnosticAction::Flattened,
                    FidelityImpact::PartialContent,
                    "Markdown has no section-boundary node; section flow is concatenated deterministically.",
                    MarkdownReason::SectionBoundary,
                );
            }
            if !header_footer_set_is_empty(&section.headers)
                || !header_footer_set_is_empty(&section.footers)
            {
                self.warn_location(
                    format!("document section {section_index}"),
                    "section header or footer reference",
                    DiagnosticAction::Omitted,
                    FidelityImpact::PartialContent,
                    "Section header/footer references are outside the Markdown subset.",
                    MarkdownReason::SectionHeaderFooter,
                );
            }
            for (block_index, block) in section.blocks.iter().enumerate() {
                let location = format!("document section {section_index} block {block_index}");
                let (list, continues_item) = match block {
                    DocumentBlock::Paragraph(paragraph) => {
                        (paragraph.list.as_ref(), paragraph.continues_item)
                    }
                    _ => (None, None),
                };
                let continues_item = continues_item.filter(|_| list.is_none());
                if list.is_none()
                    && continues_item.is_none()
                    && !matches!(block, DocumentBlock::Table(_))
                {
                    self.open_list_items.clear();
                }
                match block {
                    DocumentBlock::Paragraph(paragraph) => {
                        let markdown = self.write_paragraph(paragraph, &location, false);
                        let continued = continues_item.and_then(|level| self.enter_item(level));
                        if list.is_some_and(|item| {
                            self.open_list_items
                                .last()
                                .is_some_and(|open| open.blank && open.level < item.level)
                        }) {
                            self.output.pop();
                        }
                        let markdown = match (list, continued) {
                            (Some(item), _) => {
                                self.warn_changed_marker(item, &location);
                                self.write_list_item(item, &markdown)
                            }
                            (None, Some(item)) => {
                                blocks::indent_lines(&markdown, &item.continuation)
                            }
                            (None, None) => markdown,
                        };
                        self.push_block(&markdown);
                    }
                    DocumentBlock::Table(table) => {
                        let item = self.enter_item_table(table);
                        if let Some(markdown) = self.write_table(table, &location) {
                            let markdown = match item {
                                Some(item) => blocks::indent_lines(&markdown, &item.continuation),
                                None => markdown,
                            };
                            self.push_block(&markdown);
                        }
                    }
                    DocumentBlock::PageBreak => self.push_block(PAGE_BREAK_MARKER),
                    DocumentBlock::Image(_) => self.warn_location(
                        location,
                        "image block",
                        DiagnosticAction::Omitted,
                        FidelityImpact::PartialContent,
                        "Markdown image serialization is outside the declared local-media subset.",
                        MarkdownReason::ImageNotWritten,
                    ),
                }
            }
        }

        if self.diagnostic_limit_exceeded {
            return Err(MarkdownWriteError::LimitExceeded {
                resource: "diagnostic count",
                limit: MAX_DIAGNOSTICS,
            });
        }
        if self.output.len() > MAX_OUTPUT_BYTES {
            return Err(MarkdownWriteError::OutputTooLarge {
                limit: MAX_OUTPUT_BYTES,
            });
        }
        if !self.output.is_empty() && !self.output.ends_with('\n') {
            self.output.push('\n');
        }
        Ok(MarkdownWriteReport {
            markdown: self.output,
            diagnostics: self.diagnostics,
        })
    }
}

mod blocks;
mod diagnostics;
mod paragraph;
mod runs;
mod tables;
