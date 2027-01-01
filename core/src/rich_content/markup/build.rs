use std::collections::BTreeMap;

use super::{
    MarkupReadError, MAX_BLOCKS, MAX_DEPTH, MAX_INLINE_WORK, MAX_LINE_VISITS, MAX_TABLE_CELLS,
    MAX_TEXT_BYTES, TICK_INTERVAL,
};
use crate::rich_content::bidi::first_strong_direction;
use crate::rich_content::reasons::MarkupReason;
use crate::rich_content::{
    Diagnostic, DiagnosticAction, DiagnosticCode, DiagnosticLocation, DiagnosticSeverity, Document,
    DocumentBlock, DocumentSection, FidelityImpact, HeadingLevel, Link, ListItem, Metadata,
    Paragraph, ParagraphStyle, Run, SimpleTable, TableCell, TableRow, TextDirection, TextStyle,
};

#[cfg(test)]
thread_local! {
    pub(super) static CELLS_BUILT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(super) fn count_built(cells: usize) {
    CELLS_BUILT.with(|built| built.set(built.get() + cells));
}

const LAST_LIST_LEVEL: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Note {
    Include,
    Raw,
    Macro,
    Image,
    LinkUnsafe,
    Definition,
    ReferenceLiteral,
    Conditional,
    Math,
    Diagram,
    Callout,
    QuoteFlattened,
    SidebarFlattened,
    DefinitionListFlattened,
    FieldListFlattened,
    ThematicBreak,
    LevelClamped,
    TableSimplified,
    CodeBlock,
    ScriptFormatting,
}

struct Spec {
    code: DiagnosticCode,
    construct: &'static str,
    action: DiagnosticAction,
    impact: FidelityImpact,
    reason: MarkupReason,
    message: &'static str,
}

impl Note {
    fn spec(self) -> Spec {
        use DiagnosticAction::*;
        use DiagnosticCode::*;
        use FidelityImpact::*;
        let (code, construct, action, impact, reason, message) = match self {
            Self::Include => (
                ExternalResource,
                "include directive",
                Omitted,
                PartialContent,
                MarkupReason::IncludeDropped,
                "Include directives are never followed, so no other file was read; dropped: {count}.",
            ),
            Self::Raw => (
                UnsafeContent,
                "raw output block",
                Omitted,
                PartialContent,
                MarkupReason::RawDropped,
                "Raw and passthrough output is never passed on; dropped: {count}.",
            ),
            Self::Macro => (
                UnsafeContent,
                "macro or directive",
                Omitted,
                PartialContent,
                MarkupReason::MacroDropped,
                "Macros and directives that run code, read files or embed media are not evaluated; dropped: {count}.",
            ),
            Self::Image => (
                ExternalResource,
                "image",
                Substituted,
                PartialContent,
                MarkupReason::ImageReferenced,
                "Referenced images are counted and never fetched; a placeholder with the description is kept; referenced: {count}.",
            ),
            Self::LinkUnsafe => (
                ExternalResource,
                "unsafe hyperlink target",
                Omitted,
                PartialContent,
                MarkupReason::LinkUnsafe,
                "Only inert http, https, and simple mailto links are retained; link text remains local; affected: {count}.",
            ),
            Self::Definition => (
                UnsupportedContent,
                "attribute or definition",
                Omitted,
                Minor,
                MarkupReason::DefinitionDropped,
                "Attribute entries and substitution, role or metadata definitions are not evaluated; dropped: {count}.",
            ),
            Self::ReferenceLiteral => (
                UnsupportedContent,
                "attribute reference",
                Normalized,
                Minor,
                MarkupReason::ReferenceLiteral,
                "Attribute references are kept as written and never evaluated; found: {count}.",
            ),
            Self::Conditional => (
                UnsupportedContent,
                "conditional directive",
                Omitted,
                Minor,
                MarkupReason::ConditionalDropped,
                "Conditional directives are not evaluated and their lines are dropped, while the content between them is kept; dropped: {count}.",
            ),
            Self::Math => (
                UnsupportedContent,
                "math",
                Normalized,
                PartialContent,
                MarkupReason::SourceKept,
                "Source text is kept as written because math needs a renderer; found: {count}.",
            ),
            Self::Diagram => (
                UnsupportedContent,
                "diagram",
                Normalized,
                PartialContent,
                MarkupReason::SourceKept,
                "Source text is kept as written because diagram needs a renderer; found: {count}.",
            ),
            Self::Callout => (
                UnsupportedContent,
                "callout",
                Normalized,
                Minor,
                MarkupReason::SourceKept,
                "Source text is kept as written because callout needs a renderer; found: {count}.",
            ),
            Self::QuoteFlattened => (
                UnsupportedContent,
                "block quote",
                Flattened,
                PartialContent,
                MarkupReason::BlockFlattened,
                "Structure is not represented; its text is retained in flow order; found: {count}.",
            ),
            Self::SidebarFlattened => (
                UnsupportedContent,
                "sidebar or example",
                Flattened,
                PartialContent,
                MarkupReason::BlockFlattened,
                "Structure is not represented; its text is retained in flow order; found: {count}.",
            ),
            Self::DefinitionListFlattened => (
                UnsupportedContent,
                "definition list",
                Flattened,
                PartialContent,
                MarkupReason::BlockFlattened,
                "Structure is not represented; its text is retained in flow order; found: {count}.",
            ),
            Self::FieldListFlattened => (
                UnsupportedContent,
                "field list",
                Flattened,
                PartialContent,
                MarkupReason::BlockFlattened,
                "Structure is not represented; its text is retained in flow order; found: {count}.",
            ),
            Self::ThematicBreak => (
                UnsupportedContent,
                "thematic break",
                Omitted,
                Minor,
                MarkupReason::ThematicBreakOmitted,
                "The canonical model has no thematic break; found: {count}.",
            ),
            Self::LevelClamped => (
                UnsupportedContent,
                "section level",
                Normalized,
                Minor,
                MarkupReason::HeadingLevelClamped,
                "Section levels below level six are written at level six; affected: {count}.",
            ),
            Self::TableSimplified => (
                UnsupportedContent,
                "table",
                Normalized,
                Minor,
                MarkupReason::TableSimplified,
                "Cell spans, alignment and nested content are flattened into plain cells; affected: {count}.",
            ),
            Self::ScriptFormatting => (
                UnsupportedContent,
                "script formatting",
                Normalized,
                Minor,
                MarkupReason::ScriptFormattingPlain,
                "Superscript and subscript are retained as plain text because the canonical model has no matching capability; found: {count}.",
            ),
            Self::CodeBlock => (
                UnsupportedContent,
                "code block",
                Normalized,
                PartialContent,
                MarkupReason::CodeBlockNormalized,
                "Code blocks are retained as a paragraph of code-styled text because the canonical model supports code spans only; found: {count}.",
            ),
        };
        Spec {
            code,
            construct,
            action,
            impact,
            reason,
            message,
        }
    }

    fn diagnostic(self, count: usize) -> Diagnostic {
        let spec = self.spec();
        Diagnostic {
            code: spec.code,
            severity: DiagnosticSeverity::Warning,
            location: DiagnosticLocation::default(),
            construct: spec.construct.to_owned(),
            action: spec.action,
            fidelity_impact: spec.impact,
            message: spec.message.replace("{count}", &count.to_string()),
            reason: Some(
                spec.reason
                    .reason()
                    .with("construct", spec.construct)
                    .with("count", count),
            ),
        }
    }
}

pub(super) struct Builder<'a> {
    pub(super) blocks: Vec<DocumentBlock>,
    pub(super) metadata: Metadata,
    notes: BTreeMap<Note, usize>,
    block_count: usize,
    cell_count: usize,
    text_bytes: usize,
    visits: usize,
    work: usize,
    cancelled: &'a dyn Fn() -> bool,
}

impl<'a> Builder<'a> {
    pub(super) fn new(cancelled: &'a dyn Fn() -> bool) -> Self {
        Self {
            blocks: Vec::new(),
            metadata: Metadata::default(),
            notes: BTreeMap::new(),
            block_count: 0,
            cell_count: 0,
            text_bytes: 0,
            visits: 0,
            work: 0,
            cancelled,
        }
    }

    pub(super) fn note(&mut self, note: Note) {
        self.note_many(note, 1);
    }

    pub(super) fn note_many(&mut self, note: Note, count: usize) {
        if count > 0 {
            *self.notes.entry(note).or_default() += count;
        }
    }

    pub(super) fn spend(&mut self, units: usize) {
        self.work = self.work.saturating_add(units);
    }

    pub(super) fn spend_links(&mut self, runs: &[Run]) {
        self.spend(
            runs.iter()
                .filter_map(|run| run.link.as_ref())
                .fold(0usize, |bytes, link| {
                    bytes
                        .saturating_add(link.target.len())
                        .saturating_add(link.title.as_ref().map_or(0, String::len))
                }),
        );
    }

    pub(super) fn exhausted(&self) -> bool {
        self.work > MAX_INLINE_WORK
    }

    pub(super) fn tick(&mut self) -> Result<(), MarkupReadError> {
        self.visits += 1;
        if self.visits > MAX_LINE_VISITS {
            return Err(MarkupReadError::LimitExceeded {
                resource: "line visits",
                limit: MAX_LINE_VISITS,
            });
        }
        if self.exhausted() {
            return Err(MarkupReadError::LimitExceeded {
                resource: "inline scan work",
                limit: MAX_INLINE_WORK,
            });
        }
        if self.visits.is_multiple_of(TICK_INTERVAL) && (self.cancelled)() {
            return Err(MarkupReadError::Cancelled);
        }
        Ok(())
    }

    pub(super) fn enter(&self, depth: usize) -> Result<usize, MarkupReadError> {
        if depth >= MAX_DEPTH {
            return Err(MarkupReadError::LimitExceeded {
                resource: "nesting depth",
                limit: MAX_DEPTH,
            });
        }
        Ok(depth + 1)
    }

    pub(super) fn charge(&mut self, blocks: usize, text: usize) -> Result<(), MarkupReadError> {
        self.block_count += blocks;
        self.text_bytes += text;
        if self.block_count > MAX_BLOCKS {
            return Err(MarkupReadError::LimitExceeded {
                resource: "block count",
                limit: MAX_BLOCKS,
            });
        }
        if self.text_bytes > MAX_TEXT_BYTES {
            return Err(MarkupReadError::LimitExceeded {
                resource: "text bytes",
                limit: MAX_TEXT_BYTES,
            });
        }
        Ok(())
    }

    pub(super) fn check_cells(&self, adding: usize) -> Result<(), MarkupReadError> {
        if self.cell_count.saturating_add(adding) > MAX_TABLE_CELLS {
            return Err(MarkupReadError::LimitExceeded {
                resource: "table cells",
                limit: MAX_TABLE_CELLS,
            });
        }
        Ok(())
    }

    fn paragraph(
        &mut self,
        runs: Vec<Run>,
        heading: Option<HeadingLevel>,
        list: Option<ListItem>,
    ) -> Result<Paragraph, MarkupReadError> {
        let runs = merge_runs(runs);
        let text: String = runs.iter().map(|run| run.text.as_str()).collect();
        self.charge(1, text.len())?;
        let mut runs = runs;
        for run in &mut runs {
            if first_strong_direction(&run.text) == TextDirection::RightToLeft {
                run.style.direction = Some(TextDirection::RightToLeft);
            }
        }
        Ok(Paragraph {
            style: ParagraphStyle {
                heading,
                direction: first_strong_direction(&text),
                ..ParagraphStyle::default()
            },
            runs,
            list,
            continues_item: None,
        })
    }

    pub(super) fn push_paragraph(&mut self, runs: Vec<Run>) -> Result<(), MarkupReadError> {
        if runs.iter().all(|run| run.text.trim().is_empty()) {
            return Ok(());
        }
        let paragraph = self.paragraph(runs, None, None)?;
        self.blocks.push(DocumentBlock::Paragraph(paragraph));
        Ok(())
    }

    pub(super) fn push_heading(
        &mut self,
        level: usize,
        runs: Vec<Run>,
    ) -> Result<(), MarkupReadError> {
        let clamped = level.clamp(1, 6);
        if clamped != level {
            self.note(Note::LevelClamped);
        }
        let heading = match clamped {
            1 => HeadingLevel::Level1,
            2 => HeadingLevel::Level2,
            3 => HeadingLevel::Level3,
            4 => HeadingLevel::Level4,
            5 => HeadingLevel::Level5,
            _ => HeadingLevel::Level6,
        };
        let paragraph = self.paragraph(runs, Some(heading), None)?;
        self.blocks.push(DocumentBlock::Paragraph(paragraph));
        Ok(())
    }

    pub(super) fn push_list_item(
        &mut self,
        level: usize,
        number: Option<u32>,
        runs: Vec<Run>,
    ) -> Result<(), MarkupReadError> {
        let level = level.min(LAST_LIST_LEVEL);
        let marker = number.map_or_else(
            || if level % 3 == 1 { "o" } else { "•" }.to_owned(),
            |number| format!("{number}."),
        );
        self.push_marked_item(level, number, marker, runs)
    }

    pub(super) fn push_marked_item(
        &mut self,
        level: usize,
        number: Option<u32>,
        marker: String,
        runs: Vec<Run>,
    ) -> Result<(), MarkupReadError> {
        let paragraph = self.paragraph(
            runs,
            None,
            Some(ListItem {
                level: level.min(LAST_LIST_LEVEL) as u8,
                number,
                marker,
            }),
        )?;
        self.blocks.push(DocumentBlock::Paragraph(paragraph));
        Ok(())
    }

    pub(super) fn push_code_block(&mut self, lines: &[&str]) -> Result<(), MarkupReadError> {
        self.note(Note::CodeBlock);
        self.push_code(lines)
    }

    pub(super) fn push_code(&mut self, lines: &[&str]) -> Result<(), MarkupReadError> {
        let mut end = lines.len();
        while end > 0 && lines[end - 1].trim().is_empty() {
            end -= 1;
        }
        let start = lines[..end]
            .iter()
            .position(|line| !line.trim().is_empty())
            .unwrap_or(end);
        let text = lines[start..end].join("\n");
        if text.is_empty() {
            return Ok(());
        }
        let run = Run {
            text,
            style: TextStyle {
                name: Some("code".into()),
                ..TextStyle::default()
            },
            ..Run::default()
        };
        let paragraph = self.paragraph(vec![run], None, None)?;
        self.blocks.push(DocumentBlock::Paragraph(paragraph));
        Ok(())
    }

    pub(super) fn push_labelled(
        &mut self,
        label: &str,
        content: Vec<Run>,
    ) -> Result<(), MarkupReadError> {
        let text: String = content.iter().map(|run| run.text.as_str()).collect();
        let mut runs = vec![bold(label), plain(" ")];
        runs.extend(content);
        let mut paragraph = self.paragraph(runs, None, None)?;
        paragraph.style.direction = first_strong_direction(&text);
        self.blocks.push(DocumentBlock::Paragraph(paragraph));
        Ok(())
    }

    pub(super) fn push_label(&mut self, label: &str) -> Result<(), MarkupReadError> {
        self.push_paragraph(vec![bold(label)])
    }

    pub(super) fn cell(&mut self, runs: Vec<Run>) -> Result<TableCell, MarkupReadError> {
        let paragraphs = if runs.iter().all(|run| run.text.is_empty()) {
            Vec::new()
        } else {
            vec![self.paragraph(runs, None, None)?]
        };
        Ok(TableCell { paragraphs })
    }

    pub(super) fn push_table(&mut self, rows: Vec<Vec<TableCell>>) -> Result<(), MarkupReadError> {
        let width = rows.iter().map(Vec::len).max().unwrap_or(0);
        if width == 0 {
            return Ok(());
        }
        let cells = width.saturating_mul(rows.len());
        self.check_cells(cells)?;
        self.cell_count += cells;
        let mut table = SimpleTable::default();
        for mut cells in rows {
            #[cfg(test)]
            count_built(width - cells.len());
            while cells.len() < width {
                cells.push(TableCell::default());
            }
            table.rows.push(TableRow { cells });
        }
        self.charge(1, 0)?;
        self.blocks.push(DocumentBlock::Table(table));
        Ok(())
    }

    pub(super) fn nested(&mut self) -> Self {
        Self {
            blocks: Vec::new(),
            metadata: Metadata::default(),
            notes: std::mem::take(&mut self.notes),
            ..*self
        }
    }

    pub(super) fn leave(self) -> Nested {
        Nested {
            blocks: self.blocks,
            notes: self.notes,
            counts: [
                self.block_count,
                self.text_bytes,
                self.visits,
                self.work,
                self.cell_count,
            ],
        }
    }

    pub(super) fn absorb(&mut self, nested: Nested) -> TableCell {
        self.notes = nested.notes;
        [
            self.block_count,
            self.text_bytes,
            self.visits,
            self.work,
            self.cell_count,
        ] = nested.counts;
        let mut cell = TableCell::default();
        for block in nested.blocks {
            match block {
                DocumentBlock::Paragraph(mut paragraph) => {
                    if let Some(item) = paragraph.list.take() {
                        paragraph
                            .runs
                            .insert(0, plain(&format!("{} ", item.marker)));
                    }
                    cell.paragraphs.push(paragraph);
                }
                DocumentBlock::Table(table) => {
                    for row in table.rows {
                        cell.paragraphs.extend(joined_row(row));
                    }
                }
                _ => {}
            }
        }
        cell
    }

    pub(super) fn finish(mut self, dropped: Vec<Diagnostic>) -> Result<Document, MarkupReadError> {
        if self.exhausted() {
            return Err(MarkupReadError::LimitExceeded {
                resource: "inline scan work",
                limit: MAX_INLINE_WORK,
            });
        }
        let mut diagnostics = dropped;
        diagnostics.extend(
            std::mem::take(&mut self.notes)
                .into_iter()
                .map(|(note, count)| note.diagnostic(count)),
        );
        Ok(Document {
            metadata: self.metadata,
            sections: vec![DocumentSection {
                blocks: self.blocks,
                ..DocumentSection::default()
            }],
            diagnostics,
            ..Document::default()
        })
    }
}

pub(super) fn plain(text: &str) -> Run {
    Run {
        text: text.to_owned(),
        ..Run::default()
    }
}

pub(super) fn bold(text: &str) -> Run {
    Run {
        text: text.to_owned(),
        style: TextStyle {
            bold: true,
            ..TextStyle::default()
        },
        ..Run::default()
    }
}

pub(super) fn styled(text: &str, style: &TextStyle, link: &Option<Link>) -> Run {
    Run {
        text: text.to_owned(),
        style: style.clone(),
        link: link.clone(),
        image: None,
    }
}

pub(super) fn code_style() -> TextStyle {
    TextStyle {
        name: Some("code".into()),
        ..TextStyle::default()
    }
}

fn merge_runs(runs: Vec<Run>) -> Vec<Run> {
    let mut merged: Vec<Run> = Vec::new();
    for run in runs {
        if run.text.is_empty() {
            continue;
        }
        match merged.last_mut() {
            Some(previous) if previous.style == run.style && previous.link == run.link => {
                previous.text.push_str(&run.text);
            }
            _ => merged.push(run),
        }
    }
    merged
}

pub(super) struct Nested {
    blocks: Vec<DocumentBlock>,
    notes: BTreeMap<Note, usize>,
    counts: [usize; 5],
}

fn joined_row(row: TableRow) -> Option<Paragraph> {
    let paragraphs = row.cells.into_iter().flat_map(|cell| cell.paragraphs);
    paragraphs.reduce(|mut row, next| {
        row.runs.push(plain("; "));
        row.runs.extend(next.runs);
        row
    })
}

#[cfg(test)]
mod work_tests;
