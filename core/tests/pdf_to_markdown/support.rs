use crate::common::options::options_for;
use std::fs;
use std::path::{Path, PathBuf};

use iqleb_core::rich_content::{read_markdown_file, Document};
use iqleb_core::{convert, ConvertReport, IqlebError, OutputFormat};
use tempfile::TempDir;

pub(super) use crate::pdf_to_docx_support::{image_page, paragraph_texts, text_page, write_pdf};

pub(super) fn convert_to_markdown(
    source: &Path,
    directory: &TempDir,
) -> Result<(ConvertReport, String, PathBuf), IqlebError> {
    let destination = directory.path().join("converted.md");
    let options = options_for(OutputFormat::Markdown);
    let report = convert(source, &destination, &options, |_| {})?;
    let markdown = fs::read_to_string(&destination).expect("read Markdown output");
    Ok((report, markdown, destination))
}

pub(super) fn reopened(destination: &Path) -> Document {
    read_markdown_file(destination)
        .expect("Markdown reader reopens the output")
        .document
}
