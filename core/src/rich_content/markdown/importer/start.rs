use super::*;

impl MarkdownImporter {
    pub(super) fn start(&mut self, tag: Tag<'_>, range: Range<usize>) {
        match tag {
            Tag::Paragraph => {
                if self.table.is_none() {
                    let paragraph = self.adopt_item(ParagraphBuilder::default(), range);
                    self.block = Some(FlowBlock::Paragraph(paragraph));
                }
            }
            Tag::Heading { level, .. } => {
                let paragraph = self.adopt_item(ParagraphBuilder::heading(level), range);
                self.block = Some(FlowBlock::Heading(paragraph));
            }
            Tag::Table(alignments) => {
                if alignments
                    .iter()
                    .any(|alignment| *alignment != Alignment::None)
                {
                    self.warn(
                        DiagnosticCode::UnsupportedContent,
                        "table alignment",
                        DiagnosticAction::Normalized,
                        FidelityImpact::Minor,
                        "GFM column alignment is not represented by the canonical simple-table model.",
                        MarkdownReason::TableAlignmentDropped,
                        range.clone(),
                    );
                }
                match self.take_item_list() {
                    Some(item) => {
                        self.block = Some(FlowBlock::Paragraph(
                            ParagraphBuilder::default().with_list(Some(item)),
                        ));
                        self.flush_block();
                    }
                    None => self.flush_item_text(range),
                }
                self.table = Some(TableBuilder::default());
            }
            Tag::TableRow => {
                if let Some(table) = &mut self.table {
                    table.current_row.clear();
                }
            }
            Tag::TableCell => {
                if let Some(table) = &mut self.table {
                    table.current_cell = Some(ParagraphBuilder::default());
                }
            }
            Tag::Emphasis => self.push_inline(InlineContext::Emphasis, range),
            Tag::Strong => self.push_inline(InlineContext::Strong, range),
            Tag::Link {
                link_type,
                dest_url,
                title,
                ..
            } => {
                let target = match link_type {
                    LinkType::Email => format!("mailto:{dest_url}"),
                    _ => dest_url.into_string(),
                };
                let link = if safe_link_target(&target) {
                    Some(Link {
                        target,
                        title: (!title.is_empty())
                            .then(|| self.strip_xml_invalid(&title, range.start).into_owned()),
                    })
                } else {
                    self.warn(
                        DiagnosticCode::ExternalResource,
                        "unsafe hyperlink target",
                        DiagnosticAction::Omitted,
                        FidelityImpact::PartialContent,
                        "Only inert http, https, and simple mailto links are retained; link text remains local.",
                        MarkdownReason::LinkUnsafeOmitted,
                        range.clone(),
                    );
                    None
                };
                self.push_inline(InlineContext::Link(link), range);
            }
            Tag::Image { .. } => self.warn(
                DiagnosticCode::ExternalResource,
                "image",
                DiagnosticAction::Omitted,
                FidelityImpact::PartialContent,
                "Markdown images are not imported because the canonical model accepts only local media catalogs.",
                MarkdownReason::ImageNotImported,
                range,
            ),
            Tag::CodeBlock(_) => {
                self.warn(
                    DiagnosticCode::UnsupportedContent,
                    "code block",
                    DiagnosticAction::Normalized,
                    FidelityImpact::PartialContent,
                    "Code blocks are retained as a paragraph of code-styled text because the canonical model supports code spans only.",
                    MarkdownReason::CodeBlockNormalized,
                    range.clone(),
                );
                if self.table.is_none() {
                    let paragraph = self.adopt_item(ParagraphBuilder::code_block(), range);
                    self.block = Some(FlowBlock::NormalizedCodeBlock(paragraph));
                }
            }
            Tag::BlockQuote(kind) => {
                self.warn(
                    DiagnosticCode::UnsupportedContent,
                    "block quote",
                    DiagnosticAction::Flattened,
                    FidelityImpact::PartialContent,
                    "Block-quote structure is not represented; nested paragraph text is retained in flow order.",
                    MarkdownReason::BlockQuoteFlattened,
                    range.clone(),
                );
                self.quote_depth += 1;
                if let (Some(kind), true) = (kind, self.table.is_none()) {
                    let mut title = self.adopt_item(ParagraphBuilder::default(), range);
                    title.append(
                        match kind {
                            BlockQuoteKind::Note => "Note:",
                            BlockQuoteKind::Tip => "Tip:",
                            BlockQuoteKind::Important => "Important:",
                            BlockQuoteKind::Warning => "Warning:",
                            BlockQuoteKind::Caution => "Caution:",
                        },
                        false,
                    );
                    self.block = Some(FlowBlock::Paragraph(title));
                    self.flush_block();
                }
            }
            Tag::List(start) => self
                .lists
                .push(start.map(|start| u32::try_from(start).unwrap_or(u32::MAX))),
            Tag::Item => {
                if self.table.is_none() {
                    self.flush_block();
                    let item = self.next_list_item(range);
                    self.block = Some(FlowBlock::Paragraph(ParagraphBuilder::list_item(Some(
                        item,
                    ))));
                }
                self.list_item_depth += 1;
            }
            Tag::HtmlBlock => {
                if self.table.is_none() {
                    self.html_item_list = self.take_item_list();
                    self.flush_item_text(range);
                }
            }
            Tag::TableHead => {}
            Tag::FootnoteDefinition(_) => self.warn(
                DiagnosticCode::UnsupportedContent,
                "footnote definition",
                DiagnosticAction::Flattened,
                FidelityImpact::PartialContent,
                "Footnote definitions are not represented; their text is retained as a paragraph in flow order.",
                MarkdownReason::FootnoteDefinitionFlattened,
                range,
            ),
            Tag::Strikethrough => self.push_inline(InlineContext::Strikethrough, range),
            Tag::Superscript | Tag::Subscript => self.warn(
                DiagnosticCode::UnsupportedContent,
                "script formatting",
                DiagnosticAction::Normalized,
                FidelityImpact::Minor,
                "Superscript and subscript are retained as plain text because the canonical model has no matching capability.",
                MarkdownReason::ScriptFormattingPlain,
                range,
            ),
            Tag::MetadataBlock(_) => self.warn(
                DiagnosticCode::UnsupportedContent,
                "metadata block",
                DiagnosticAction::Omitted,
                FidelityImpact::PartialContent,
                "Markdown metadata blocks are outside the declared semantic subset.",
                MarkdownReason::MetadataBlockOmitted,
                range,
            ),
            Tag::DefinitionList | Tag::DefinitionListTitle | Tag::DefinitionListDefinition => {
                self.warn(
                    DiagnosticCode::UnsupportedContent,
                    "definition list",
                    DiagnosticAction::Flattened,
                    FidelityImpact::PartialContent,
                    "Definition-list structure is not represented; its text is retained in flow order.",
                    MarkdownReason::DefinitionListFlattened,
                    range,
                );
            }
        }
    }
}
