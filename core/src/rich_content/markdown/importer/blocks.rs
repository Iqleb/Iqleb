use super::*;

impl MarkdownImporter {
    pub(super) fn push_inline(&mut self, context: InlineContext, range: Range<usize>) {
        self.open_list_item_paragraph();
        if let Some(paragraph) = self.active_paragraph_mut() {
            paragraph.push_inline(context);
        } else {
            self.warn(
                DiagnosticCode::UnsupportedContent,
                "inline markup outside a paragraph",
                DiagnosticAction::Omitted,
                FidelityImpact::PartialContent,
                "Inline markup was not attached to a supported paragraph or table cell.",
                MarkdownReason::InlineMarkupOrphaned,
                range,
            );
        }
    }

    pub(super) fn pop_inline(&mut self, expected: fn(&InlineContext) -> bool) {
        if let Some(paragraph) = self.active_paragraph_mut() {
            paragraph.pop_inline(expected);
        }
    }

    pub(super) fn flush_block(&mut self) {
        if let Some(block) = self.block.take() {
            let role = match &block {
                FlowBlock::Heading(_) => (PreviewBlockKind::Heading, None),
                FlowBlock::NormalizedCodeBlock(_) => (PreviewBlockKind::Code, None),
                FlowBlock::Paragraph(_) if self.list_item_depth > 0 => (
                    PreviewBlockKind::ListItem,
                    u8::try_from(self.list_item_depth).ok(),
                ),
                FlowBlock::Paragraph(_) if self.quote_depth > 0 => (PreviewBlockKind::Quote, None),
                FlowBlock::Paragraph(_) => (PreviewBlockKind::Paragraph, None),
            };
            self.push_block(block.finish(), role);
        }
    }

    pub(super) fn item_level(&self) -> Option<u8> {
        (self.list_item_depth > 0)
            .then(|| self.lists.len().saturating_sub(1).min(LAST_LIST_LEVEL) as u8)
    }

    pub(super) fn continuation_of(&self, list: &Option<ListItem>) -> Option<u8> {
        list.is_none().then(|| self.item_level()).flatten()
    }

    pub(super) fn release_last_list_item(&mut self) {
        if let Some(DocumentBlock::Paragraph(paragraph)) = self.blocks.last_mut() {
            if paragraph.style.name.as_deref() == Some(TIGHT_PARAGRAPH_STYLE) {
                paragraph.style.name = None;
            }
        }
    }

    pub(super) fn push_block(&mut self, block: DocumentBlock, role: PreviewRole) {
        self.blocks.push(block);
        self.roles.push(role);
    }

    pub(super) fn flush_item_text(&mut self, range: Range<usize>) {
        let dropped = self
            .block
            .take_if(|block| block.paragraph_mut().runs.is_empty());
        if dropped.is_some_and(|mut block| block.paragraph_mut().list.is_some()) {
            self.warn_marker_omitted(range);
        }
        self.flush_block();
    }

    pub(super) fn warn_marker_omitted(&mut self, range: Range<usize>) {
        self.warn(
            DiagnosticCode::UnsupportedContent,
            "list",
            DiagnosticAction::Omitted,
            FidelityImpact::Minor,
            "A list item that starts with an HTML block that has no text, such as a comment, is written without its bullet or number.",
            MarkdownReason::ListMarkerOmitted,
            range,
        );
    }

    pub(super) fn flush_item_marker(&mut self) {
        self.block.take_if(|block| {
            let paragraph = block.paragraph_mut();
            paragraph.runs.is_empty() && paragraph.list.is_none()
        });
        self.flush_block();
    }

    pub(super) fn take_item_list(&mut self) -> Option<ListItem> {
        let mut block = self.block.take_if(|block| {
            let paragraph = block.paragraph_mut();
            paragraph.runs.is_empty() && paragraph.list.is_some()
        })?;
        block.paragraph_mut().list.take()
    }

    pub(super) fn adopt_item(
        &mut self,
        paragraph: ParagraphBuilder,
        range: Range<usize>,
    ) -> ParagraphBuilder {
        let list = self.take_item_list();
        let continues_item = self.continuation_of(&list);
        self.flush_item_text(range);
        paragraph.with_list(list).with_continuation(continues_item)
    }

    pub(super) fn next_list_item(&mut self, range: Range<usize>) -> ListItem {
        let depth = self.lists.len().saturating_sub(1);
        if depth > LAST_LIST_LEVEL {
            self.warn(
                DiagnosticCode::UnsupportedContent,
                "list",
                DiagnosticAction::Flattened,
                FidelityImpact::Minor,
                "List nesting beyond Word's 9 levels is written at level 9; item text and order are kept.",
                MarkdownReason::ListDepthClamped,
                range,
            );
        }
        let number = self
            .lists
            .last_mut()
            .and_then(Option::as_mut)
            .map(|next| std::mem::replace(next, next.saturating_add(1)));
        let level = depth.min(LAST_LIST_LEVEL);
        ListItem {
            level: level as u8,
            number,
            marker: number.map_or_else(
                || if level % 3 == 1 { "o" } else { "•" }.to_owned(),
                |number| format!("{number}."),
            ),
        }
    }
}
