use super::support::*;
use crate::common::to_markdown;
use iqleb_core::rich_content::{read_markdown, DiagnosticAction, DiagnosticCode, FidelityImpact};
use iqleb_core::DocumentConversionFidelity;
use std::fs;

#[test]
fn api_extracts_headings_paragraphs_tables_and_unicode_to_markdown() {
    let (_temp, input) = fixture();
    let output_dir = tempfile::tempdir().expect("output dir");
    let output = output_dir.path().join("representative.md");

    let report = to_markdown(&input, &output).expect("DOCX markdown conversion");

    let markdown = fs::read_to_string(&output).expect("read output markdown");
    assert!(
        markdown.contains("# ***R\\&D 🚀 مرحبا***"),
        "expected heading with bold+italic, got:\n{markdown}"
    );
    assert!(
        markdown.contains("שלום"),
        "expected Hebrew paragraph, got:\n{markdown}"
    );
    assert!(
        markdown.contains("[HTTPS link](<https://example.invalid/report?q=1#top> \"External example\")[Mail link](<mailto:reader@example.invalid>)[Bookmark](<#bookmark>)"),
        "expected safe links, got:\n{markdown}"
    );
    assert!(
        markdown.contains("| A1 | B1 |\n| --- | --- |\n| A2 | B2 |"),
        "expected GFM table, got:\n{markdown}"
    );
    assert!(
        markdown.contains("End of section one\n\nSection two inherits furniture"),
        "expected sequential body text, got:\n{markdown}"
    );

    assert_eq!(report.rows, 0);
    assert_eq!(report.output_bytes, markdown.len() as u64);
    let document = report.document.expect("document report");
    assert_eq!(document.pages, None);
    assert_eq!(document.fallback_pages, 0);
    assert_eq!(
        document.fidelity,
        DocumentConversionFidelity::MarkdownSemanticEditable
    );

    let reimported = read_markdown(&markdown).expect("reopen markdown with read_markdown");
    assert!(
        !reimported.document.sections.is_empty(),
        "reimported document should contain sections"
    );
}

#[test]
fn omissions_produce_structured_diagnostics() {
    let (_temp, input) = fixture();
    let output_dir = tempfile::tempdir().expect("output dir");
    let output = output_dir.path().join("representative.md");

    let report = to_markdown(&input, &output).expect("DOCX markdown conversion");
    let diagnostics = report.document.expect("document report").diagnostics;

    assert!(diagnostics.iter().any(|d| {
        d.construct == "headers and footers"
            && d.action == DiagnosticAction::Omitted
            && d.fidelity_impact == FidelityImpact::PartialContent
    }));

    assert!(diagnostics.iter().any(|d| {
        d.construct == "metadata"
            && d.action == DiagnosticAction::Omitted
            && d.fidelity_impact == FidelityImpact::PartialContent
    }));

    assert!(diagnostics.iter().any(|d| {
        d.construct == "image block"
            && d.action == DiagnosticAction::Omitted
            && d.fidelity_impact == FidelityImpact::PartialContent
    }));

    assert!(diagnostics
        .iter()
        .all(|d| d.construct != "unsafe hyperlink target"));

    assert!(diagnostics.iter().any(|d| {
        d.code == DiagnosticCode::UnsupportedContent && d.construct == "drawing layout"
    }));
}

#[test]
fn multi_paragraph_table_cells_are_joined_with_a_space_and_noted() {
    let mut parts = Parts::default();
    parts.document = parts.document.replace(
        "<w:tc><w:p><w:r><w:t>A1</w:t></w:r></w:p></w:tc>",
        "<w:tc><w:p><w:r><w:t>A1 primary</w:t></w:r></w:p><w:p><w:r><w:t>A1 secondary</w:t></w:r></w:p></w:tc>",
    );
    let (_temp, input) = fixture_with_parts(&parts);
    let output_dir = tempfile::tempdir().expect("output dir");
    let output = output_dir.path().join("multi_cell.md");

    let report = to_markdown(&input, &output).expect("DOCX markdown conversion");
    let markdown = fs::read_to_string(&output).unwrap();
    assert!(
        markdown.contains("| A1 primary A1 secondary | B1 |"),
        "{markdown}"
    );

    let diagnostics = report.document.expect("document report").diagnostics;
    assert!(diagnostics.iter().any(|d| {
        d.construct == "multiple cell paragraphs"
            && d.action == DiagnosticAction::Normalized
            && d.fidelity_impact == FidelityImpact::Minor
    }));
}

#[test]
fn heading_and_cell_boundary_spaces_survive_docx_markdown_round_trip() {
    let run = |text: &str| format!("<w:r><w:t xml:space=\"preserve\">{text}</w:t></w:r>");
    let heading = |text: &str| {
        format!(
            "<w:p><w:pPr><w:outlineLvl w:val=\"0\"/></w:pPr>{}</w:p>",
            run(text)
        )
    };
    let document = format!(
        "<?xml version=\"1.0\"?><w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{}{}<w:tbl><w:tr><w:tc><w:p>{}</w:p></w:tc><w:tc><w:p>{}</w:p></w:tc></w:tr></w:tbl><w:p>{}</w:p></w:body></w:document>",
        heading(" lead"),
        heading("trail "),
        run(" cell "),
        run("   "),
        run(" para ")
    );
    let parts = Parts {
        document,
        ..Parts::default()
    };
    let (_temp, input) = fixture_with_parts(&parts);
    let output_dir = tempfile::tempdir().expect("output dir");
    let output = output_dir.path().join("boundary.md");

    to_markdown(&input, &output).expect("DOCX markdown conversion");
    let markdown = fs::read_to_string(&output).unwrap();
    assert_eq!(
        markdown,
        "# &#32;lead\n\n# trail&#32;\n\n| &#32;cell&#32; | &#32; &#32; |\n| --- | --- |\n\n&#32;para&#32;\n"
    );
    let reread = read_markdown(&markdown).expect("Markdown reads back");
    let texts: Vec<String> = reread
        .document
        .sections
        .iter()
        .flat_map(|section| &section.blocks)
        .map(|block| format!("{block:?}"))
        .collect();
    for expected in [
        "\" lead\"",
        "\"trail \"",
        "\" cell \"",
        "\"   \"",
        "\" para \"",
    ] {
        assert!(
            texts.iter().any(|text| text.contains(expected)),
            "{expected} in {texts:?}"
        );
    }
}
