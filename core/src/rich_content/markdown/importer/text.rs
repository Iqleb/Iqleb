use super::*;

impl MarkdownImporter {
    pub(super) fn open_list_item_paragraph(&mut self) {
        if self.table.is_none() && self.block.is_none() && self.list_item_depth > 0 {
            self.block = Some(FlowBlock::Paragraph(
                ParagraphBuilder::list_item(None).with_continuation(self.item_level()),
            ));
        }
    }

    pub(super) fn strip_xml_invalid<'a>(&mut self, text: &'a str, start: usize) -> Cow<'a, str> {
        let (cleaned, dropped) = drop_xml_invalid(text);
        for character in dropped {
            let entry = self
                .references
                .entry(character.character)
                .or_insert((0, start + character.first_offset));
            entry.0 += character.count;
        }
        cleaned
    }

    pub(super) fn strip_carriage_returns<'a>(
        &mut self,
        text: &'a str,
        start: usize,
    ) -> Cow<'a, str> {
        let text = if std::mem::take(&mut self.after_carriage_return) {
            text.strip_prefix('\n').unwrap_or(text)
        } else {
            text
        };
        self.after_carriage_return = text.ends_with('\r');
        let (normalized, found) = normalize_carriage_returns(text);
        if let Some(character) = found {
            let entry = self
                .references
                .entry(character.character)
                .or_insert((0, start + character.first_offset));
            entry.0 += character.count;
        }
        normalized
    }

    pub(super) fn append(&mut self, text: &str, code: bool, range: Range<usize>) {
        let text = self.strip_xml_invalid(text, range.start);
        let text = &*self.strip_carriage_returns(&text, range.start);
        if !text.trim().is_empty() {
            self.open_list_item_paragraph();
        }
        let code = code || matches!(&self.block, Some(FlowBlock::NormalizedCodeBlock(_)));
        if let Some(paragraph) = self.active_paragraph_mut() {
            paragraph.append(text, code);
        } else if !text.trim().is_empty() {
            self.warn(
                DiagnosticCode::UnsupportedContent,
                "unscoped text",
                DiagnosticAction::Omitted,
                FidelityImpact::PartialContent,
                "Text outside a supported Markdown block could not be represented safely.",
                MarkdownReason::UnscopedText,
                range,
            );
        }
    }

    pub(super) fn active_paragraph_mut(&mut self) -> Option<&mut ParagraphBuilder> {
        if let Some(table) = &mut self.table {
            return table.current_cell.as_mut();
        }
        self.block.as_mut().map(FlowBlock::paragraph_mut)
    }
}
