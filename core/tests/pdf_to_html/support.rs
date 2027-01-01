use crate::common::options::options_for;
use std::fs;
use std::path::{Path, PathBuf};

use iqleb_core::rich_content::{read_html_file, Document};
use iqleb_core::{convert, ConvertReport, IqlebError, OutputFormat};
use tempfile::TempDir;

pub(super) use crate::pdf_to_docx_support::{image_page, paragraph_texts, text_page, write_pdf};

pub(super) fn convert_to_html(
    source: &Path,
    directory: &TempDir,
) -> Result<(ConvertReport, String, PathBuf), IqlebError> {
    let destination = directory.path().join("converted.html");
    let options = options_for(OutputFormat::Html);
    let report = convert(source, &destination, &options, |_| {})?;
    let html = fs::read_to_string(&destination).expect("read HTML output");
    Ok((report, html, destination))
}

pub(super) fn reopened(destination: &Path) -> Document {
    read_html_file(destination, &|| false)
        .expect("HTML reader reopens the output")
        .document
}
