use super::*;

#[derive(Default)]
pub(super) struct MarkdownImporter {
    html: HtmlText,
    inline_html: HtmlText,
    math_events: Vec<(Event<'static>, Range<usize>)>,
    blocks: Vec<DocumentBlock>,
    pub(super) diagnostics: Vec<Diagnostic>,
    pub(super) references: BTreeMap<char, (usize, usize)>,
    after_carriage_return: bool,
    block: Option<FlowBlock>,
    table: Option<TableBuilder>,
    list_item_depth: usize,
    html_item_list: Option<ListItem>,
    lists: Vec<Option<u32>>,
    quote_depth: usize,
    roles: Vec<PreviewRole>,
}

impl MarkdownImporter {
    pub(super) fn push(&mut self, event: Event<'_>, range: Range<usize>) {
        let ends_block = match &event {
            Event::Start(tag) => !is_inline(&tag.to_end()),
            Event::End(tag) => !is_inline(tag),
            _ => false,
        };
        if ends_block {
            self.skip_inline_math();
            self.inline_html.finish();
            return self.push_event(event, range);
        }
        if self.inline_html.in_math() {
            return self.hold_math(event, range);
        }
        match event {
            Event::Text(_)
            | Event::Code(_)
            | Event::SoftBreak
            | Event::HardBreak
            | Event::InlineMath(_)
            | Event::DisplayMath(_)
            | Event::FootnoteReference(_)
                if self.inline_html.hidden() => {}
            Event::InlineHtml(value) if self.inline_html.hidden() => {
                self.raw_html(&value, false, range)
            }
            _ => self.push_event(event, range),
        }
    }

    fn push_event(&mut self, event: Event<'_>, range: Range<usize>) {
        match event {
            Event::Start(tag) => self.start(tag, range),
            Event::End(tag) => self.end(tag, range),
            Event::Text(text) => self.append(&text, false, range),
            Event::Code(text) => self.append(&text, true, range),
            Event::SoftBreak => self.append(" ", false, range),
            Event::HardBreak => {
                self.warn(
                    DiagnosticCode::UnsupportedContent,
                    "hard line break",
                    DiagnosticAction::Normalized,
                    FidelityImpact::Minor,
                    "Markdown hard line breaks are retained as a newline inside the paragraph.",
                    MarkdownReason::HardBreakKept,
                    range,
                );
                self.append("\n", false, 0..0);
            }
            Event::Html(value) | Event::InlineHtml(value)
                if is_br_tag(&value) && !self.html.preformatted() && !self.html.in_math() =>
            {
                self.push(Event::HardBreak, range);
            }
            Event::Html(value) => self.raw_html(&value, true, range),
            Event::InlineHtml(value) => self.raw_html(&value, false, range),
            Event::Rule => {
                if self.table.is_none() {
                    self.flush_item_marker();
                }
                self.warn(
                    DiagnosticCode::UnsupportedContent,
                    "thematic break",
                    DiagnosticAction::Omitted,
                    FidelityImpact::PartialContent,
                    "Thematic breaks are not page breaks in the Iqleb Markdown subset.",
                    MarkdownReason::ThematicBreakOmitted,
                    range,
                );
            }
            Event::FootnoteReference(label) => {
                self.warn(
                    DiagnosticCode::UnsupportedContent,
                    "footnote reference",
                    DiagnosticAction::Normalized,
                    FidelityImpact::Minor,
                    "Footnote references are not represented; the reference is retained as literal [^label] text.",
                    MarkdownReason::FootnoteReferenceLiteral,
                    range,
                );
                self.append(&format!("[^{label}]"), false, 0..0);
            }
            Event::TaskListMarker(checked) => {
                self.warn(
                    DiagnosticCode::UnsupportedContent,
                    "task-list marker",
                    DiagnosticAction::Normalized,
                    FidelityImpact::Minor,
                    "Task-list state is retained as plain text because the canonical model has no task-list capability.",
                    MarkdownReason::TaskListText,
                    range,
                );
                self.append(if checked { "[x] " } else { "[ ] " }, false, 0..0);
            }
            Event::InlineMath(value) => self.math(&value, "$", range),
            Event::DisplayMath(value) => self.math(&value, "$$", range),
        }
    }

    fn math(&mut self, value: &str, delimiter: &str, range: Range<usize>) {
        self.warn(
            DiagnosticCode::UnsupportedContent,
            "math",
            DiagnosticAction::Normalized,
            FidelityImpact::PartialContent,
            "Math markup is retained as plain text because the canonical model has no math capability.",
            MarkdownReason::MathText,
            range,
        );
        self.append(&format!("{delimiter}{value}{delimiter}"), false, 0..0);
    }

    pub(super) fn trim_heading_tail(&mut self, closing: bool) {
        self.skip_inline_math();
        if let Some(FlowBlock::Heading(paragraph)) = &mut self.block {
            paragraph.trim_end_matches(is_space_or_tab);
            if closing {
                paragraph.trim_end_matches(|character| character == '#');
                paragraph.trim_end_matches(is_space_or_tab);
            }
        }
    }

    pub(super) fn finish(mut self) -> (Document, Vec<PreviewRole>) {
        self.flush_block();
        let document = Document {
            sections: vec![DocumentSection {
                blocks: self.blocks,
                ..DocumentSection::default()
            }],
            diagnostics: self.diagnostics,
            ..Document::default()
        };
        (document, self.roles)
    }
}

fn is_inline(tag: &TagEnd) -> bool {
    matches!(
        tag,
        TagEnd::Emphasis
            | TagEnd::Strong
            | TagEnd::Strikethrough
            | TagEnd::Superscript
            | TagEnd::Subscript
            | TagEnd::Link
            | TagEnd::Image
    )
}

mod blocks;
mod diagnostics;
mod end;
mod html;
mod start;
mod text;
