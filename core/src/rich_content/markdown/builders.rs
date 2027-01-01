use super::*;
use crate::rich_content::html::runs_together;

pub(super) enum FlowBlock {
    Paragraph(ParagraphBuilder),
    Heading(ParagraphBuilder),
    NormalizedCodeBlock(ParagraphBuilder),
}

impl FlowBlock {
    pub(super) fn paragraph_mut(&mut self) -> &mut ParagraphBuilder {
        match self {
            Self::Paragraph(paragraph)
            | Self::Heading(paragraph)
            | Self::NormalizedCodeBlock(paragraph) => paragraph,
        }
    }

    pub(super) fn finish(self) -> DocumentBlock {
        match self {
            Self::Paragraph(paragraph)
            | Self::Heading(paragraph)
            | Self::NormalizedCodeBlock(paragraph) => DocumentBlock::Paragraph(paragraph.finish()),
        }
    }
}

#[derive(Default)]
pub(super) struct ParagraphBuilder {
    style: ParagraphStyle,
    pub(super) runs: Vec<Run>,
    inline: Vec<InlineContext>,
    pub(super) gap: bool,
    pub(super) after_math: bool,
    pub(super) collapse: bool,
    pub(super) list: Option<ListItem>,
    pub(super) continues_item: Option<u8>,
}

#[derive(Clone)]
pub(super) enum InlineContext {
    Emphasis,
    Strong,
    Strikethrough,
    Link(Option<Link>),
}

impl ParagraphBuilder {
    pub(super) fn list_item(list: Option<ListItem>) -> Self {
        Self {
            style: ParagraphStyle {
                name: Some(TIGHT_PARAGRAPH_STYLE.into()),
                ..ParagraphStyle::default()
            },
            list,
            ..Self::default()
        }
    }

    pub(super) fn with_continuation(mut self, level: Option<u8>) -> Self {
        self.continues_item = level;
        self
    }

    pub(super) fn with_list(mut self, list: Option<ListItem>) -> Self {
        self.list = list;
        self
    }

    pub(super) fn heading(level: MarkdownHeadingLevel) -> Self {
        Self {
            style: ParagraphStyle {
                heading: Some(match level {
                    MarkdownHeadingLevel::H1 => HeadingLevel::Level1,
                    MarkdownHeadingLevel::H2 => HeadingLevel::Level2,
                    MarkdownHeadingLevel::H3 => HeadingLevel::Level3,
                    MarkdownHeadingLevel::H4 => HeadingLevel::Level4,
                    MarkdownHeadingLevel::H5 => HeadingLevel::Level5,
                    MarkdownHeadingLevel::H6 => HeadingLevel::Level6,
                }),
                ..ParagraphStyle::default()
            },
            ..Self::default()
        }
    }

    pub(super) fn code_block() -> Self {
        Self {
            runs: Vec::new(),
            ..Self::default()
        }
    }

    pub(super) fn trim_end_matches(&mut self, pattern: fn(char) -> bool) {
        while let Some(run) = self.runs.last_mut() {
            if run.style.name.as_deref() == Some("code") {
                break;
            }
            run.text.truncate(run.text.trim_end_matches(pattern).len());
            if !run.text.is_empty() {
                break;
            }
            self.runs.pop();
        }
    }

    pub(super) fn ends_with_whitespace(&self) -> bool {
        self.runs
            .last()
            .is_some_and(|run| run.text.ends_with(char::is_whitespace))
    }

    pub(super) fn trim_final_newline(&mut self) {
        if let Some(run) = self.runs.last_mut() {
            if run.text.ends_with('\n') {
                run.text.pop();
            }
            if run.text.is_empty() {
                self.runs.pop();
            }
        }
    }

    pub(super) fn push_inline(&mut self, context: InlineContext) {
        self.inline.push(context);
    }

    pub(super) fn pop_inline(&mut self, expected: fn(&InlineContext) -> bool) {
        if self.inline.last().is_some_and(expected) {
            self.inline.pop();
        }
    }

    pub(super) fn append(&mut self, text: &str, code: bool) {
        let mut text = text;
        if std::mem::take(&mut self.collapse) {
            let trimmed = text.trim_start();
            self.gap |= trimmed.len() != text.len();
            text = trimmed;
            self.collapse = text.is_empty();
        }
        if text.is_empty() {
            return;
        }
        if std::mem::take(&mut self.after_math) {
            self.gap |= self
                .runs
                .last()
                .is_some_and(|run| runs_together(&run.text, text));
        }
        if std::mem::take(&mut self.gap)
            && !text.starts_with(char::is_whitespace)
            && self
                .runs
                .last()
                .is_some_and(|run| !run.text.ends_with(char::is_whitespace))
        {
            self.append(" ", code);
        }
        let mut style = TextStyle::default();
        let mut link = None;
        for context in &self.inline {
            match context {
                InlineContext::Emphasis => style.italic = true,
                InlineContext::Strong => style.bold = true,
                InlineContext::Strikethrough => style.strikethrough = true,
                InlineContext::Link(target) => link = target.clone(),
            }
        }
        if code {
            style.name = Some("code".into());
        }
        if let Some(previous) = self.runs.last_mut() {
            if previous.style == style && previous.link == link {
                previous.text.push_str(text);
                return;
            }
        }
        self.runs.push(Run {
            text: text.into(),
            style,
            link,
            image: None,
        });
    }

    pub(super) fn finish(mut self) -> Paragraph {
        self.style.direction = first_strong_direction(
            &self
                .runs
                .iter()
                .map(|run| run.text.as_str())
                .collect::<String>(),
        );
        for run in &mut self.runs {
            if first_strong_direction(&run.text) == TextDirection::RightToLeft {
                run.style.direction = Some(TextDirection::RightToLeft);
            }
        }
        Paragraph {
            style: self.style,
            runs: self.runs,
            list: self.list,
            continues_item: self.continues_item,
        }
    }
}

#[derive(Default)]
pub(super) struct TableBuilder {
    pub(super) rows: Vec<TableRow>,
    pub(super) current_row: Vec<TableCell>,
    pub(super) current_cell: Option<ParagraphBuilder>,
}
