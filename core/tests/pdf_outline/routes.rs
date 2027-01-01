use iqleb_core::{convert, OutputFormat};

use super::support::{convert_text, fixture};
use crate::common::{options::options_for, packages};

fn zip_part(source: &std::path::Path, to: OutputFormat, part: &str) -> String {
    let directory = tempfile::tempdir().unwrap();
    let destination = directory.path().join("converted");
    convert(source, &destination, &options_for(to), |_| {}).expect("the PDF converts");
    packages::zip_part(&destination, part)
}

#[test]
fn html_writes_headings_and_nested_lists() {
    let html = convert_text(&fixture("tagged.pdf"), OutputFormat::Html);

    assert!(
        html.contains("Overview</h1>") && html.contains("Details</h2>"),
        "{html}"
    );
    assert!(html.contains("<ol>") && html.contains("<ul>"), "{html}");
}

#[test]
fn docx_styles_inferred_headings() {
    let xml = zip_part(
        &fixture("size-headings.pdf"),
        OutputFormat::Docx,
        "word/document.xml",
    );

    assert!(
        xml.contains("IqlebHeading1") && xml.contains("IqlebHeading3"),
        "{xml}"
    );
}

#[test]
fn the_epub_navigation_document_lists_the_headings() {
    let nav = zip_part(
        &fixture("size-headings.pdf"),
        OutputFormat::Epub,
        "OEBPS/nav.xhtml",
    );

    for title in ["Annual Report", "Results", "Regional Notes"] {
        assert!(nav.contains(&format!(">{title}</a>")), "{title}: {nav}");
    }
}

#[test]
fn plain_text_keeps_the_list_markers() {
    let text = convert_text(&fixture("glyph-lists.pdf"), OutputFormat::PlainText);

    assert!(
        text.contains("- alpha\n") && text.contains("  - gamma nested\n"),
        "{text}"
    );
}
