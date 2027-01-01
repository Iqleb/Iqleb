use crate::common::convert_to;
pub(super) use crate::common::rich::{base64, blocks, images, paragraph_texts, PNG};
use iqleb_core::rich_content::{read_notebook, Document, NotebookReadError};
use iqleb_core::OutputFormat;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use tempfile::TempDir;

pub(super) const JPEG: &[u8] = &[
    0xff, 0xd8, 0xff, 0xc0, 0x00, 0x11, 0x08, 0x00, 0x02, 0x00, 0x03, 0x03, 0x01, 0x11, 0x00, 0x02,
    0x11, 0x00, 0x03, 0x11, 0x00, 0xff, 0xd9,
];

pub(super) fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("notebook")
        .join(name)
}

pub(super) fn copy_fixture(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::copy(fixture(name), &path).expect("copy fixture");
    path
}

pub(super) fn notebook(cells: Vec<Value>) -> Value {
    json!({
        "nbformat": 4,
        "nbformat_minor": 5,
        "metadata": {"language_info": {"name": "python"}},
        "cells": cells,
    })
}

pub(super) fn markdown_cell(source: &str) -> Value {
    json!({"cell_type": "markdown", "metadata": {}, "source": source})
}

pub(super) fn code_cell(source: &str, outputs: Vec<Value>) -> Value {
    json!({"cell_type": "code", "execution_count": 1, "metadata": {}, "outputs": outputs, "source": source})
}

pub(super) fn raw_cell(source: &str) -> Value {
    json!({"cell_type": "raw", "metadata": {}, "source": source})
}

pub(super) fn stream(name: &str, text: &str) -> Value {
    json!({"output_type": "stream", "name": name, "text": text})
}

pub(super) fn display(data: Value) -> Value {
    json!({"output_type": "display_data", "metadata": {}, "data": data})
}

pub(super) fn write(dir: &Path, bytes: impl AsRef<[u8]>) -> PathBuf {
    let path = dir.join("book.ipynb");
    std::fs::write(&path, bytes).expect("write notebook");
    path
}

pub(super) const TARGETS: [OutputFormat; 3] = [
    OutputFormat::Markdown,
    OutputFormat::PlainText,
    OutputFormat::Html,
];

pub(super) fn text_of(name: &str, target: OutputFormat) -> String {
    let dir = TempDir::new().expect("tempdir");
    let path = copy_fixture(dir.path(), name);
    std::fs::read_to_string(convert_to(&path, target)).expect("output")
}

pub(super) fn convert_value(book: &Value, target: OutputFormat) -> String {
    let dir = TempDir::new().expect("tempdir");
    let path = write(dir.path(), serde_json::to_vec(book).unwrap());
    std::fs::read_to_string(convert_to(&path, target)).expect("output")
}

pub(super) fn read_bytes(bytes: impl AsRef<[u8]>) -> Result<Document, NotebookReadError> {
    let dir = TempDir::new().expect("tempdir");
    read_notebook(&write(dir.path(), bytes)).map(|report| report.document)
}

pub(super) fn read_value(value: &Value) -> Document {
    read_bytes(serde_json::to_vec(value).expect("serialize")).expect("read notebook")
}

pub(super) fn refusal(bytes: impl AsRef<[u8]>) -> (&'static str, String) {
    match read_bytes(bytes).expect_err("the notebook must be refused") {
        NotebookReadError::Refused {
            code,
            stage,
            message,
            ..
        } => (code, format!("{stage}: {message}")),
        other => panic!("unexpected error {other}"),
    }
}

pub(super) fn diagnostic_message(document: &Document, construct: &str) -> Option<String> {
    document
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.construct == construct)
        .map(|diagnostic| diagnostic.message.clone())
}
