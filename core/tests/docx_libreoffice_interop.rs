use crate::common::{to_markdown, to_plain_text};
use std::fs;
use std::path::PathBuf;

fn libreoffice_docx() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/docx/interop-libreoffice-writer.docx")
}

#[test]
fn libreoffice_writer_docx_converts_to_markdown_with_its_structure() {
    let directory = tempfile::tempdir().unwrap();
    let output = directory.path().join("out.md");
    to_markdown(&libreoffice_docx(), &output).expect("DOCX to Markdown");
    assert_eq!(
        fs::read_to_string(output).unwrap(),
        "# Quarterly Report\n\n\
Intro paragraph with \\*stars\\*, under\\_score, \\[brackets\\] and a pipe | char.\n\n\
## Details\n\n\
- First item\n\n\
- Second item\n\n\
1. Step one\n\n\
2. Step two\n\n\
| Name | Value |\n| --- | --- |\n| Alpha | 42 |\n\n\
See [the documentation](<https://example.com/docs>) for more.\n\n\
مرحبا بالعالم\n\n\
Unicode: café naïve Ελληνικά\n"
    );
}

#[test]
fn libreoffice_writer_docx_converts_to_plain_text_in_reading_order() {
    let directory = tempfile::tempdir().unwrap();
    let output = directory.path().join("out.txt");
    to_plain_text(&libreoffice_docx(), &output).expect("DOCX to text");
    assert_eq!(
        fs::read_to_string(output).unwrap(),
        "Quarterly Report\n\n\
Intro paragraph with *stars*, under_score, [brackets] and a pipe | char.\n\n\
Details\n\n\
• First item\n\n\
• Second item\n\n\
1. Step one\n\n\
2. Step two\n\n\
Name | Value\nAlpha | 42\n\n\
See the documentation for more.\n\n\
مرحبا بالعالم\n\n\
Unicode: café naïve Ελληνικά\n"
    );
}
