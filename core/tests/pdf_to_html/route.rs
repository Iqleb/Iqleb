use crate::pdf_to_docx_support::fixture;

use iqleb_core::{
    allowed_outputs, default_output_format, DocumentConversionFidelity, InputFormat, OutputFormat,
};

use super::support::{convert_to_html, paragraph_texts, reopened, text_page, write_pdf};

#[test]
fn pdf_offers_html_and_still_defaults_to_docx() {
    assert!(allowed_outputs(InputFormat::Pdf).contains(&OutputFormat::Html));
    assert_eq!(default_output_format(InputFormat::Pdf), OutputFormat::Docx);
}

#[test]
fn text_pages_become_one_reflowed_html5_document() {
    let directory = tempfile::tempdir().unwrap();
    let (report, html, destination) =
        convert_to_html(&fixture("page-tree-order.pdf"), &directory).unwrap();

    assert!(html.starts_with("<!DOCTYPE html>"), "{html}");
    assert!(html.contains("<html"), "{html}");
    assert!(!html.contains("<hr"), "{html}");
    let document = report.document.expect("structured document report");
    assert_eq!(document.pages, Some(2));
    assert_eq!(document.fallback_pages, 0);
    assert_eq!(
        document.fidelity,
        DocumentConversionFidelity::ReflowedEditable
    );
    assert_eq!(report.output_bytes, html.len() as u64);
    assert_eq!(
        paragraph_texts(&reopened(&destination)),
        ["First", "Second"]
    );
}

#[test]
fn a_rectangular_table_becomes_an_html_table() {
    let directory = tempfile::tempdir().unwrap();
    let (_, html, _) = convert_to_html(&fixture("rectangular-table.pdf"), &directory).unwrap();

    assert!(html.contains("<table>"), "{html}");
    assert_eq!(html.matches("<tr>").count(), 2, "{html}");
    for cell in ["A", "B", "C", "D"] {
        assert!(html.contains(&format!(">{cell}<")), "{html}");
    }
}

#[test]
fn markup_in_pdf_text_is_escaped_and_nothing_is_active() {
    let directory = tempfile::tempdir().unwrap();
    let page = text_page(&["<script>alert\\(1\\)</script>", "<img src=x onerror=boom>"]);
    let source = write_pdf(&directory, "hostile.pdf", &[page]);
    let (_, html, _) = convert_to_html(&source, &directory).unwrap();

    let lowered = html.to_ascii_lowercase();
    assert!(!lowered.contains("<script"), "{html}");
    assert!(!lowered.contains("<img src=x"), "{html}");
    assert!(lowered.contains("&lt;script&gt;"), "{html}");
    assert!(!lowered.contains("javascript:"), "{html}");
}
