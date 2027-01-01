use std::fs;
use std::path::Path;

use iqleb_core::rich_content::{read_markdown, write_docx};
use iqleb_core::{
    convert_on_existing, ConversionCancellation, ConvertOptions, OnExisting, OutputFormat,
};

const PDF: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/pdf/page-tree-order.pdf"
);

const MARKDOWN: &str = "# Title\n\nalpha & <beta>\n\n- one\n- two\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\nمرحبا بالعالم\n\nlast paragraph\n";

fn convert(
    input: &Path,
    directory: &Path,
    name: &str,
    verify_structure: bool,
) -> (Option<&'static str>, Vec<u8>) {
    let output = directory.join(name);
    let options = ConvertOptions {
        to: OutputFormat::Markdown,
        verify_structure,
        ..ConvertOptions::default()
    };
    let report = convert_on_existing(
        input,
        &output,
        &options,
        OnExisting::Replace,
        &ConversionCancellation::new(),
        |_| {},
    )
    .expect("convert");
    (report.verification, fs::read(&output).expect("read output"))
}

fn assert_verified_bytes_unchanged(input: &Path) {
    let directory = tempfile::tempdir().expect("test directory");
    let (plain_marker, plain) = convert(input, directory.path(), "plain.md", false);
    let (verified_marker, verified) = convert(input, directory.path(), "verified.md", true);
    assert_eq!(plain_marker, None);
    assert_eq!(verified_marker, Some("structural"));
    assert_eq!(plain, verified);
}

#[test]
fn docx_to_markdown_is_verified_with_unchanged_bytes() {
    let directory = tempfile::tempdir().expect("test directory");
    let input = directory.path().join("in.docx");
    write_docx(&read_markdown(MARKDOWN).expect("read").document, &input).expect("write docx");
    assert_verified_bytes_unchanged(&input);
}

#[test]
fn pdf_to_markdown_is_verified_with_unchanged_bytes() {
    assert_verified_bytes_unchanged(Path::new(PDF));
}

#[test]
fn html_to_markdown_is_verified_with_unchanged_bytes() {
    let directory = tempfile::tempdir().expect("test directory");
    let input = directory.path().join("in.html");
    fs::write(
        &input,
        "<h1>T</h1><p>one <b>two</b></p><ul><li>a</li><li>b</li></ul><table><tr><td>1</td><td>2</td></tr></table><pre>x\ny</pre>",
    )
    .expect("write input");
    assert_verified_bytes_unchanged(&input);
}

#[test]
fn plain_text_to_markdown_is_verified_with_unchanged_bytes() {
    let directory = tempfile::tempdir().expect("test directory");
    let input = directory.path().join("in.txt");
    fs::write(&input, "first line\n\nsecond # paragraph\n- not a list\n").expect("write input");
    assert_verified_bytes_unchanged(&input);
}
