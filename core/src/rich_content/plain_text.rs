use thiserror::Error;

use super::reasons::TextReason;
use super::{
    Diagnostic, DiagnosticAction, DiagnosticCode, DiagnosticLocation, DiagnosticSeverity, Document,
    DocumentBlock, FidelityImpact, Paragraph, SimpleTable,
};

pub const MAX_PLAIN_TEXT_OUTPUT_BYTES: usize = 64 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlainTextWriteReport {
    pub text: String,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum PlainTextWriteError {
    #[error("plain-text serialization rejected the document model: {0:?}")]
    InvalidDocument(super::ModelValidationError),
    #[error("plain-text output exceeded the {limit}-byte limit")]
    OutputTooLarge { limit: usize },
}

impl PlainTextWriteError {
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::InvalidDocument(_) => "invalid-document",
            Self::OutputTooLarge { .. } => "limit-exceeded",
        }
    }
}

pub fn write_plain_text(document: &Document) -> Result<PlainTextWriteReport, PlainTextWriteError> {
    document
        .validate()
        .map_err(PlainTextWriteError::InvalidDocument)?;

    let mut text = String::new();
    let mut wrote_block = false;
    for section in &document.sections {
        for block in &section.blocks {
            match block {
                DocumentBlock::Paragraph(paragraph) => {
                    if !paragraph_has_text(paragraph) {
                        continue;
                    }
                    separate_blocks(&mut text, &mut wrote_block)?;
                    append_paragraph(&mut text, paragraph, false)?;
                }
                DocumentBlock::Table(table) => {
                    if !table_has_text(table) {
                        continue;
                    }
                    separate_blocks(&mut text, &mut wrote_block)?;
                    append_table(&mut text, table)?;
                }
                DocumentBlock::Image(image) => {
                    let label =
                        image_label(image.alt_text.as_deref(), image.description.as_deref());
                    separate_blocks(&mut text, &mut wrote_block)?;
                    push_limited(&mut text, &label)?;
                }
                DocumentBlock::PageBreak => {}
            }
        }
    }

    trim_trailing_lfs(&mut text);
    if !text.is_empty() {
        push_limited(&mut text, "\n")?;
    }

    let mut diagnostics = document.diagnostics.clone();
    if !document.header_footers.is_empty() {
        diagnostics.push(Diagnostic {
            code: DiagnosticCode::UnsupportedContent,
            severity: DiagnosticSeverity::Warning,
            location: DiagnosticLocation::default(),
            construct: "headers and footers".to_owned(),
            action: DiagnosticAction::Omitted,
            fidelity_impact: FidelityImpact::PartialContent,
            message: "Plain-text output does not include header or footer content.".to_owned(),
            reason: Some(TextReason::HeadersFootersOmitted.reason()),
        });
    }
    diagnostics.push(Diagnostic {
        code: DiagnosticCode::FidelityLoss,
        severity: DiagnosticSeverity::Warning,
        location: DiagnosticLocation::default(),
        construct: "document formatting".to_owned(),
        action: DiagnosticAction::Flattened,
        fidelity_impact: FidelityImpact::Minor,
        message: "Plain-text output retains logical text but flattens headings, paragraph layout, code styling, tables, links, and direction metadata.".to_owned(),
        reason: Some(TextReason::DocumentFormattingFlattened.reason()),
    });

    Ok(PlainTextWriteReport { text, diagnostics })
}

fn separate_blocks(output: &mut String, wrote_block: &mut bool) -> Result<(), PlainTextWriteError> {
    if *wrote_block {
        trim_trailing_lfs(output);
        push_limited(output, "\n\n")?;
    }
    *wrote_block = true;
    Ok(())
}

fn trim_trailing_lfs(output: &mut String) {
    let length = output.trim_end_matches('\n').len();
    output.truncate(length);
}

fn table_has_text(table: &SimpleTable) -> bool {
    table.rows.iter().any(|row| {
        row.cells
            .iter()
            .any(|cell| cell.paragraphs.iter().any(paragraph_has_text))
    })
}

fn paragraph_has_text(paragraph: &Paragraph) -> bool {
    paragraph
        .runs
        .iter()
        .any(|run| !run.text.is_empty() || run.image.is_some())
}

fn image_label(alt_text: Option<&str>, description: Option<&str>) -> String {
    alt_text
        .filter(|text| !text.trim().is_empty())
        .or(description)
        .filter(|text| !text.trim().is_empty())
        .map(|text| {
            format!(
                "[image: {}]",
                text.replace("\r\n", "\n").replace('\r', "\n")
            )
        })
        .unwrap_or_else(|| "[image]".to_owned())
}

fn append_table(output: &mut String, table: &SimpleTable) -> Result<(), PlainTextWriteError> {
    for (row_index, row) in table.rows.iter().enumerate() {
        if row_index > 0 {
            push_limited(output, "\n")?;
        }
        for (cell_index, cell) in row.cells.iter().enumerate() {
            if cell_index > 0 {
                push_limited(output, " | ")?;
            }
            for (paragraph_index, paragraph) in cell.paragraphs.iter().enumerate() {
                if paragraph_index > 0 {
                    push_limited(output, " / ")?;
                }
                append_paragraph(output, paragraph, true)?;
            }
        }
    }
    Ok(())
}

fn append_paragraph(
    output: &mut String,
    paragraph: &Paragraph,
    table_cell: bool,
) -> Result<(), PlainTextWriteError> {
    if let Some(item) = &paragraph.list {
        if !table_cell {
            push_limited(output, &"  ".repeat(usize::from(item.level)))?;
        }
        push_limited(output, &item.marker)?;
        push_limited(output, " ")?;
    }
    let mut pending_carriage_return = false;
    for run in &paragraph.runs {
        if let Some(image) = &run.image {
            let label = image_label(image.alt_text.as_deref(), image.description.as_deref());
            push_limited(output, &label)?;
        }
        for character in run.text.chars() {
            if pending_carriage_return {
                pending_carriage_return = false;
                push_limited(output, if table_cell { " " } else { "\n" })?;
                if character == '\n' {
                    continue;
                }
            }
            match character {
                '\r' => pending_carriage_return = true,
                '\n' => push_limited(output, if table_cell { " " } else { "\n" })?,
                character => push_char_limited(output, character)?,
            }
        }
    }
    if pending_carriage_return {
        push_limited(output, if table_cell { " " } else { "\n" })?;
    }
    Ok(())
}

fn push_char_limited(output: &mut String, character: char) -> Result<(), PlainTextWriteError> {
    let mut encoded = [0; 4];
    push_limited(output, character.encode_utf8(&mut encoded))
}

fn push_limited(output: &mut String, text: &str) -> Result<(), PlainTextWriteError> {
    let length = output.len().checked_add(text.len());
    if length.is_none_or(|length| length > MAX_PLAIN_TEXT_OUTPUT_BYTES) {
        return Err(PlainTextWriteError::OutputTooLarge {
            limit: MAX_PLAIN_TEXT_OUTPUT_BYTES,
        });
    }
    output.push_str(text);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::Run;
    use super::*;

    fn paragraph(runs: &[&str]) -> Paragraph {
        Paragraph {
            runs: runs
                .iter()
                .map(|text| Run {
                    text: (*text).to_owned(),
                    ..Run::default()
                })
                .collect(),
            ..Paragraph::default()
        }
    }

    #[test]
    fn every_line_ending_is_one_lf_in_a_paragraph_and_one_space_in_a_table_cell() {
        let cases: [(&[&str], bool, &str); 10] = [
            (&["first\r\nsecond"], false, "first\nsecond"),
            (&["first\r", "\nsecond"], false, "first\nsecond"),
            (&["first\r\nsecond"], true, "first second"),
            (&["first\r", "\nsecond"], true, "first second"),
            (&["first\r", "\n"], false, "first\n"),
            (&["a\r\nb\r\nc"], false, "a\nb\nc"),
            (&["first\rsecond"], false, "first\nsecond"),
            (&["first\nsecond"], false, "first\nsecond"),
            (&["first\r"], false, "first\n"),
            (&["first\r"], true, "first "),
        ];
        for (runs, table_cell, expected) in cases {
            let mut output = String::new();
            append_paragraph(&mut output, &paragraph(runs), table_cell).expect("paragraph write");
            assert_eq!(output, expected, "{runs:?} table_cell={table_cell}");
        }
    }
}
