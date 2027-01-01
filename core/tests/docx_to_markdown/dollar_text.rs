use super::support::*;
use crate::common;
use crate::common::options::options_for;
use iqleb_core::{convert_to_writer, OutputFormat};
use std::fs;

fn convert_bytes(input: &std::path::Path, to: OutputFormat) -> Vec<u8> {
    let mut bytes = Vec::new();
    let options = options_for(to);
    convert_to_writer(input, &options, &mut bytes, |_| {}).expect("conversion");
    bytes
}

fn dollar_round_trip(document_body: &str) -> (String, String, String) {
    let document = format!(
        "<?xml version=\"1.0\"?><w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{document_body}</w:body></w:document>"
    );
    let (temp, input) = fixture_with_parts(&Parts {
        document,
        ..Parts::default()
    });
    let markdown = convert_bytes(&input, OutputFormat::Markdown);
    let reread = common::write_file(temp.path(), "reread.md", &markdown);
    let docx_text = String::from_utf8(convert_bytes(&input, OutputFormat::PlainText)).unwrap();
    let reread_text = String::from_utf8(convert_bytes(&reread, OutputFormat::PlainText)).unwrap();
    (String::from_utf8(markdown).unwrap(), docx_text, reread_text)
}

#[test]
fn dollar_text_in_a_paragraph_reads_back_unchanged() {
    for runs in [
        vec!["$a_b$ and $x*y$"],
        vec!["$x_1$"],
        vec!["$\\alpha$"],
        vec!["$\\ge 8\\text{MiB}$ and $\\rightarrow$"],
        vec!["costs $5 and $10"],
        vec!["a $ b"],
        vec!["ends with $"],
        vec!["$$"],
        vec!["$$x\\\\y$$"],
        vec!["\\$"],
        vec!["price \\$5 and \\$10"],
        vec!["$a", "_b$"],
        vec!["US$5 for *basic* or US$10"],
        vec!["$(a+b)$, $[x]$ &lt;y&gt; $z$."],
    ] {
        let (markdown, docx_text, reread_text) = dollar_round_trip(&paragraph(&runs));
        assert_eq!(reread_text, docx_text, "{runs:?} written as {markdown:?}");
    }
}

#[test]
fn dollar_text_in_a_heading_reads_back_unchanged() {
    let body = "<w:p><w:pPr><w:outlineLvl w:val=\"1\"/></w:pPr><w:r><w:t>Heading $a_b$ and $x*y$</w:t></w:r></w:p>";
    let (markdown, docx_text, reread_text) = dollar_round_trip(body);
    assert_eq!(reread_text, docx_text, "{markdown:?}");
}

#[test]
fn dollar_text_in_a_table_cell_reads_back_unchanged() {
    let cell = |text: &str| format!("<w:tc>{}</w:tc>", paragraph(&[text]));
    let body = format!(
        "<w:tbl><w:tr>{}{}</w:tr><w:tr>{}{}</w:tr></w:tbl>",
        cell("h $a_b$"),
        cell("h2 $x*y$"),
        cell("costs $5 and $10"),
        cell("$")
    );
    let (markdown, docx_text, reread_text) = dollar_round_trip(&body);
    assert_eq!(reread_text, docx_text, "{markdown:?}");
}

#[test]
fn dollar_text_in_a_list_item_reads_back_unchanged() {
    let item = "<w:p><w:pPr><w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr></w:pPr><w:r><w:t>item $a_b$ and $x*y$</w:t></w:r></w:p>";
    let (markdown, docx_text, reread_text) = dollar_round_trip(item);
    assert_eq!(reread_text, docx_text, "{markdown:?}");
}

#[test]
fn dollar_text_in_a_hyperlink_reads_back_unchanged() {
    let body = "<w:p><w:hyperlink r:id=\"rHttps\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><w:r><w:t>link $a_b$ and $x*y$</w:t></w:r></w:hyperlink></w:p>";
    let (markdown, docx_text, reread_text) = dollar_round_trip(body);
    assert_eq!(reread_text, docx_text, "{markdown:?}");
}

#[test]
fn dollar_text_inside_styled_runs_reads_back_unchanged() {
    let body = "<w:p><w:r><w:rPr><w:b/></w:rPr><w:t>$a_b$</w:t></w:r><w:r><w:t xml:space=\"preserve\"> and </w:t></w:r><w:r><w:rPr><w:i/></w:rPr><w:t>$x*y$</w:t></w:r></w:p>";
    let (markdown, docx_text, reread_text) = dollar_round_trip(body);
    assert_eq!(reread_text, docx_text, "{markdown:?}");
}

#[test]
fn dollar_text_writes_a_literal_dollar_escape() {
    let (markdown, _, _) = dollar_round_trip(&paragraph(&["$a_b$ and $x*y$", " costs $5"]));
    assert_eq!(markdown, "\\$a\\_b\\$ and \\$x\\*y\\$ costs \\$5\n");
}

#[test]
fn dollar_in_a_code_run_is_not_escaped() {
    let temp = tempfile::tempdir().expect("temp dir");
    let source = common::write_file(temp.path(), "code.md", "`$a_b$` and $x$\n");
    let docx = common::convert_to(&source, OutputFormat::Docx);
    let markdown = String::from_utf8(convert_bytes(&docx, OutputFormat::Markdown)).unwrap();
    assert_eq!(markdown, "`$a_b$` and \\$x\\$\n");
}

#[test]
fn repository_docs_with_math_round_trip_through_docx_markdown() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    for name in [
        "docs/reference/formats/documents.md",
        "docs/reference/formats/tabular.md",
        "docs/reference/formats/images.md",
        "docs/architecture/notes.md",
    ] {
        let source = root.join(name);
        let temp = tempfile::tempdir().expect("temp dir");
        let copy = common::write_file(
            temp.path(),
            "doc.md",
            fs::read(&source).expect("read source"),
        );
        let docx = common::convert_to(&copy, OutputFormat::Docx);
        let markdown = common::write_file(
            temp.path(),
            "reread.md",
            convert_bytes(&docx, OutputFormat::Markdown),
        );
        assert_eq!(
            convert_bytes(&markdown, OutputFormat::PlainText),
            convert_bytes(&docx, OutputFormat::PlainText),
            "{name}"
        );
    }
}
