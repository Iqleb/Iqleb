use std::io::Read;
use std::path::Path;

use super::{
    drop_xml_invalid, normalize_carriage_returns, Diagnostic, DiagnosticCode, DiagnosticLocation,
    DiagnosticSeverity, Document, DocumentBlock, DocumentSection, DroppedPosition, Paragraph,
    ParagraphStyle, Run, TextDirection, MAX_MARKDOWN_INPUT_BYTES,
};
use crate::format::InputEncoding;
use crate::read::guard::Budget;
use crate::read::{encoding, open_text, TextInput, TextSource};
use crate::{Detail, IqlebError};

const PARAGRAPH_BYTES: u64 = (size_of::<DocumentBlock>() + size_of::<Run>() + 64) as u64;

pub(crate) fn read_plain_text_file(
    path: &Path,
    declared: Option<InputEncoding>,
) -> Result<Document, IqlebError> {
    let TextInput { reader, trip } = open_text(path, TextSource::Delimited(declared))?;
    let mut bytes = Vec::new();
    reader
        .take(MAX_MARKDOWN_INPUT_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| trip.promote(encoding::text_io_error(path, true, error)))?;
    if bytes.len() > MAX_MARKDOWN_INPUT_BYTES {
        return Err(IqlebError::DocumentRefused {
            path: path.display().to_string(),
            code: "limit-exceeded",
            stage: "plain-text-read",
            message: format!(
                "Plain text input is larger than the {MAX_MARKDOWN_INPUT_BYTES}-byte limit"
            ),
        });
    }
    let text = String::from_utf8(bytes).map_err(|_| {
        encoding::invalid_utf8(path, true).unwrap_or_else(|| {
            IqlebError::read_detail(path, Detail::read_refused("the text is not valid UTF-8"))
        })
    })?;
    let budget = Budget::for_conversion(path);
    document_from_text(&text, |bytes| budget.keep("plain text paragraphs", bytes))
}

fn paragraph_count(text: &str) -> usize {
    let mut open = false;
    text.split('\n')
        .filter(|line| {
            let blank = line.trim_end().is_empty();
            let starts = !blank && !open;
            open = !blank;
            starts
        })
        .count()
}

pub(super) fn document_from_text<E>(
    text: &str,
    charge: impl FnOnce(u64) -> Result<(), E>,
) -> Result<Document, E> {
    let (text, _) = normalize_carriage_returns(text);
    let (text, dropped) = drop_xml_invalid(&text);
    let count = paragraph_count(&text);
    charge(count as u64 * PARAGRAPH_BYTES + 2 * text.len() as u64)?;
    let mut blocks = Vec::with_capacity(count.min(MAX_MARKDOWN_INPUT_BYTES));
    let mut joined = String::new();
    for line in text.split('\n').map(str::trim_end).chain(Some("")) {
        if !line.is_empty() {
            if !joined.is_empty() {
                joined.push('\n');
            }
            joined.push_str(line);
        } else if !joined.is_empty() {
            let text = std::mem::take(&mut joined);
            blocks.push(DocumentBlock::Paragraph(paragraph(text)));
        }
    }
    let diagnostics = dropped
        .iter()
        .map(|character| Diagnostic {
            code: DiagnosticCode::UnsupportedContent,
            severity: DiagnosticSeverity::Warning,
            location: DiagnosticLocation::default(),
            construct: character.construct(),
            action: character.action(),
            fidelity_impact: character.fidelity_impact(),
            message: character.message(&DroppedPosition::Unlocated),
            reason: Some(character.reason(&DroppedPosition::Unlocated)),
        })
        .collect();
    Ok(Document {
        sections: vec![DocumentSection {
            blocks,
            ..DocumentSection::default()
        }],
        diagnostics,
        ..Document::default()
    })
}

fn paragraph(text: String) -> Paragraph {
    let direction = super::bidi::first_strong_direction(&text);
    let mut run = Run {
        text,
        ..Run::default()
    };
    if direction == TextDirection::RightToLeft {
        run.style.direction = Some(direction);
    }
    Paragraph {
        style: ParagraphStyle {
            direction,
            ..ParagraphStyle::default()
        },
        runs: vec![run],
        list: None,
        continues_item: None,
    }
}

#[cfg(test)]
mod tests;
