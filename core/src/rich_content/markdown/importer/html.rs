use super::*;

impl MarkdownImporter {
    pub(super) fn raw_html(&mut self, value: &str, block: bool, range: Range<usize>) {
        if value.trim() == PAGE_BREAK_MARKER && self.active_paragraph_mut().is_none() {
            if let Some(raw) = self.html.skip_math() {
                self.html.feed(&raw);
            }
            self.flush_html_text(range.clone());
            if self.html_item_list.take().is_some() {
                self.warn_marker_omitted(range);
            }
            self.push_block(
                DocumentBlock::PageBreak,
                (PreviewBlockKind::Paragraph, None),
            );
            return;
        }
        self.warn_raw_html(range.clone());
        if block {
            self.html.feed(value);
            self.flush_html_text(range);
        } else {
            let was_hidden = self.inline_html.hidden();
            self.inline_html.feed(value);
            if self.inline_html.hidden() {
                if !was_hidden {
                    self.hide_inline();
                }
            } else if !was_hidden && html_text::is_block_tag(value) {
                if let Some(paragraph) = self.active_paragraph_mut() {
                    paragraph.gap = true;
                }
            }
        }
    }

    fn warn_raw_html(&mut self, range: Range<usize>) {
        self.warn(
            DiagnosticCode::UnsupportedContent,
            "raw HTML",
            DiagnosticAction::Flattened,
            FidelityImpact::PartialContent,
            "Raw HTML tags are ignored and their text is kept; table structure inside HTML is flattened to text, and comments, scripts and styles are omitted. Only the standalone Iqleb page-break marker is recognised.",
            MarkdownReason::RawHtml,
            range,
        );
    }

    pub(super) fn hold_math(&mut self, event: Event<'_>, range: Range<usize>) {
        let mut closed = None;
        match &event {
            Event::Text(text) | Event::Code(text) => self.inline_html.push_math_text(text),
            Event::InlineMath(text) => self.inline_html.push_math_text(&format!("${text}$")),
            Event::DisplayMath(text) => self.inline_html.push_math_text(&format!("$${text}$$")),
            Event::FootnoteReference(label) => {
                self.inline_html.push_math_text(&format!("[^{label}]"));
            }
            Event::SoftBreak | Event::HardBreak => self.inline_html.push_math_text(" "),
            Event::InlineHtml(tag) => closed = self.inline_html.feed_math_tag(tag),
            _ => {}
        }
        self.math_events.push((event.into_static(), range));
        let Some(math) = closed else { return };
        let events = std::mem::take(&mut self.math_events);
        if let Some(text) = &math.linear {
            for (event, range) in events {
                match event {
                    Event::InlineHtml(_) => self.warn_raw_html(range),
                    Event::Start(_) | Event::End(_) => self.push(event, range),
                    _ => {}
                }
            }
            self.mark_math();
            self.append(text, false, 0..0);
            self.mark_math();
        } else {
            self.inline_html.start_replay(&math);
            self.replay(events);
            self.inline_html.end_replay();
        }
    }

    pub(super) fn skip_inline_math(&mut self) {
        if self.inline_html.skip_math().is_some() {
            let events = std::mem::take(&mut self.math_events);
            self.replay(events);
        }
    }

    fn replay(&mut self, events: Vec<(Event<'static>, Range<usize>)>) {
        for (event, range) in events {
            self.push(event, range);
        }
    }

    fn mark_math(&mut self) {
        if let Some(paragraph) = self.active_paragraph_mut() {
            paragraph.after_math = true;
        }
    }

    pub(super) fn hide_inline(&mut self) {
        if let Some(paragraph) = self.active_paragraph_mut() {
            let spaced = paragraph.ends_with_whitespace();
            paragraph.trim_end_matches(char::is_whitespace);
            paragraph.gap |= spaced;
            paragraph.collapse = true;
        }
    }

    pub(super) fn flush_html_text(&mut self, range: Range<usize>) {
        for (text, preformatted) in self.html.take_paragraphs() {
            if self.table.is_none() && self.block.is_none() {
                let list = self.html_item_list.take();
                let continues_item = self.continuation_of(&list);
                self.block = Some(if preformatted {
                    FlowBlock::NormalizedCodeBlock(
                        ParagraphBuilder::code_block()
                            .with_list(list)
                            .with_continuation(continues_item),
                    )
                } else {
                    FlowBlock::Paragraph(
                        ParagraphBuilder::default()
                            .with_list(list)
                            .with_continuation(continues_item),
                    )
                });
            }
            self.append(&text, preformatted, range.clone());
            self.flush_block();
        }
    }
}
