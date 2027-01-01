use crate::common::options::options_for;
use std::fs;
use std::path::Path;

use iqleb_core::rich_content::read_docx;
use iqleb_core::{convert, OutputFormat};
use tempfile::TempDir;

pub(super) use crate::common::to_plain_text;
use crate::pdf_to_docx_support::paragraph_texts;
pub(super) use crate::pdf_to_docx_support::{fixture, image_page, output, write_pdf};

pub(super) fn lines(rows: &[(i32, i32, &str)]) -> String {
    rows.iter()
        .map(|(x, y, text)| format!("BT /F1 12 Tf 1 0 0 1 {x} {y} Tm ({text}) Tj ET"))
        .collect::<Vec<_>>()
        .join("\n")
}

pub(super) fn plain_text_of(source: &Path, directory: &TempDir) -> String {
    let destination = output(directory, "converted.txt");
    to_plain_text(source, &destination).expect("PDF converts to plain text");
    fs::read_to_string(destination).expect("plain-text output")
}

pub(super) fn docx_paragraph_texts(source: &Path, directory: &TempDir) -> Vec<String> {
    let destination = output(directory, "converted.docx");
    let options = options_for(OutputFormat::Docx);
    convert(source, &destination, &options, |_| {}).expect("PDF converts to DOCX");
    paragraph_texts(&read_docx(&destination).expect("DOCX reopens").document)
}
