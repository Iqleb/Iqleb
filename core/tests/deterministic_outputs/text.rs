use crate::common::{convert_to, write_file};
use crate::support::{assert_all_deterministic, nested_jsonl, tabular_is_deterministic, wide_csv};
use iqleb_core::OutputFormat;
use std::path::{Path, PathBuf};

fn markdown(dir: &Path) -> PathBuf {
    let mut text =
        String::from("# Report\n\nA *short* note with a [link](https://example.com).\n\n");
    for section in 0..12 {
        text += &format!(
            "## Section {section}\n\n- one\n- two\n  - three\n\n| a | b |\n|---|---|\n| {section} | **bold** |\n\nText[^{section}] with `code`.\n\n[^{section}]: Note {section}.\n\n"
        );
    }
    write_file(dir, "report.md", text)
}

fn document_is_deterministic(to: OutputFormat) {
    let dir = tempfile::tempdir().unwrap();
    let source = markdown(dir.path());
    let docx = convert_to(&source, OutputFormat::Docx);
    let pdf = convert_to(&wide_csv(dir.path()), OutputFormat::Pdf);
    let mut inputs = vec![docx, pdf];
    if to != OutputFormat::Markdown {
        inputs.push(source);
    }
    assert_all_deterministic(&inputs, to);
}

#[test]
fn csv_writer_is_deterministic() {
    let dir = tempfile::tempdir().unwrap();
    let tsv = convert_to(&wide_csv(dir.path()), OutputFormat::Tsv);
    assert_all_deterministic(&[nested_jsonl(dir.path()), tsv], OutputFormat::Csv);
}

#[test]
fn tsv_writer_is_deterministic() {
    tabular_is_deterministic(OutputFormat::Tsv);
}

#[test]
fn psv_writer_is_deterministic() {
    tabular_is_deterministic(OutputFormat::Psv);
}

#[test]
fn delimited_text_writer_is_deterministic() {
    tabular_is_deterministic(OutputFormat::DelimitedText);
}

#[test]
fn json_writer_is_deterministic() {
    tabular_is_deterministic(OutputFormat::Json);
}

#[test]
fn jsonl_writer_is_deterministic() {
    let dir = tempfile::tempdir().unwrap();
    let json = convert_to(&nested_jsonl(dir.path()), OutputFormat::Json);
    assert_all_deterministic(&[wide_csv(dir.path()), json], OutputFormat::Jsonl);
}

#[test]
fn plain_text_writer_is_deterministic() {
    document_is_deterministic(OutputFormat::PlainText);
}

#[test]
fn markdown_writer_is_deterministic() {
    document_is_deterministic(OutputFormat::Markdown);
}

#[test]
fn html_writer_is_deterministic() {
    document_is_deterministic(OutputFormat::Html);
}
