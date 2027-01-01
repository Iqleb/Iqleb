use super::support::*;
use crate::docx_import_support::{fixture, Parts, IMAGE_BYTES};
use iqleb_core::rich_content::{
    read_docx, DocumentBlock, HeadingLevel, ParagraphAlignment, TextDirection,
};
use iqleb_core::{allowed_outputs, inspect, Family, InputFormat, OutputFormat};
use std::fs;

#[test]
fn representative_docx_imports_semantics_and_preserves_safe_embedded_bytes() {
    let (_temp, path) = fixture(&Parts::default());
    let report = read_docx(&path).expect("representative DOCX imports");
    let document = &report.document;

    assert_eq!(
        document.metadata.title.as_deref(),
        Some("DOC-3 representative")
    );
    assert_eq!(document.metadata.authors, ["Iqleb fixture"]);
    assert_eq!(document.metadata.language.as_deref(), Some("ar-IL"));
    assert_eq!(document.sections.len(), 2);

    let heading = document.sections[0]
        .blocks
        .iter()
        .find_map(|block| match block {
            DocumentBlock::Paragraph(paragraph) if paragraph.style.heading.is_some() => {
                Some(paragraph)
            }
            _ => None,
        })
        .expect("heading paragraph");
    assert_eq!(heading.style.heading, Some(HeadingLevel::Level1));
    assert_eq!(heading.style.alignment, ParagraphAlignment::Center);
    assert_eq!(heading.runs[0].text, "R&D 🚀 مرحبا");
    assert!(heading.runs[0].style.bold);
    assert!(heading.runs[0].style.italic);
    assert!(heading.runs[0].style.underline);
    assert_eq!(
        heading.runs[0].style.font_family.as_deref(),
        Some("Noto Sans")
    );
    assert_eq!(heading.runs[0].style.font_size_half_points, Some(24));
    assert_eq!(heading.runs[0].style.color.expect("RGB color").red, 0x11);

    let rtl = document.sections[0]
        .blocks
        .iter()
        .find_map(|block| match block {
            DocumentBlock::Paragraph(paragraph)
                if paragraph.style.direction == TextDirection::RightToLeft =>
            {
                Some(paragraph)
            }
            _ => None,
        })
        .expect("RTL paragraph");
    assert_eq!(rtl.runs[0].text, "שלום");
    assert_eq!(
        rtl.runs[0].style.direction,
        Some(TextDirection::RightToLeft)
    );

    let links = document.sections[0]
        .blocks
        .iter()
        .filter_map(|block| match block {
            DocumentBlock::Paragraph(paragraph) => Some(paragraph),
            _ => None,
        })
        .flat_map(|paragraph| paragraph.runs.iter())
        .filter_map(|run| run.link.as_ref())
        .map(|link| link.target.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        links,
        [
            "https://example.invalid/report?q=1#top",
            "mailto:reader@example.invalid",
            "#bookmark",
        ]
    );

    let table = document.sections[0]
        .blocks
        .iter()
        .find_map(|block| match block {
            DocumentBlock::Table(table) => Some(table),
            _ => None,
        })
        .expect("simple table");
    assert_eq!(table.rows.len(), 2);
    assert!(table.rows.iter().all(|row| row.cells.len() == 2));

    let image = document.sections[0]
        .blocks
        .iter()
        .find_map(|block| match block {
            DocumentBlock::Image(image) => Some(image),
            _ => None,
        })
        .expect("embedded image");
    assert_eq!(image.alt_text.as_deref(), Some("Accessible chart"));
    assert_eq!(image.description.as_deref(), Some("Quarterly chart"));
    let embedded = document
        .media
        .get(&image.media)
        .expect("media catalog entry");
    assert_eq!(embedded.media_type, "image/png");
    assert_eq!(embedded.bytes, IMAGE_BYTES);

    let first_header = document.sections[0]
        .headers
        .default
        .as_ref()
        .expect("section header");
    let second_header = document.sections[1]
        .headers
        .default
        .as_ref()
        .expect("inherited header");
    assert_eq!(first_header, second_header);
    assert_eq!(document.header_footers.len(), 2);
    assert_eq!(
        document.header_footers[first_header].paragraphs[0].runs[0].text,
        "Representative header"
    );

    let constructs = document
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.construct.as_str())
        .collect::<Vec<_>>();
    assert_eq!(constructs, ["drawing layout", "tracked changes"]);
    document.validate().expect("canonical document is valid");
}

#[test]
fn generic_inspection_reports_document_counts_preview_and_deterministic_warnings() {
    let (_temp, path) = fixture(&Parts::default());
    let first = inspect(&path, None).expect("generic DOCX inspection");
    let second = inspect(&path, None).expect("repeat DOCX inspection");
    assert_eq!(first.family, Family::Document);
    assert_eq!(first.format, InputFormat::Docx);
    assert_eq!(
        allowed_outputs(InputFormat::Docx),
        &[
            OutputFormat::Markdown,
            OutputFormat::PlainText,
            OutputFormat::Html,
            OutputFormat::Epub,
            OutputFormat::Odt
        ]
    );
    assert!(first.image.is_none());
    let first_document = first.document.expect("document inspection payload");
    let second_document = second.document.expect("repeat document inspection payload");
    assert_eq!(first_document, second_document);
    assert_eq!(first_document.sections, 2);
    assert_eq!(first_document.tables, 1);
    assert_eq!(first_document.images, 1);
    assert_eq!(first_document.hyperlinks, 3);
    assert_eq!(first_document.header_paragraphs, 1);
    assert_eq!(first_document.footer_paragraphs, 1);
    assert!(first_document.text_preview.contains("R&D 🚀 مرحبا"));
    assert_eq!(first_document.diagnostics.len(), 2);
}

#[test]
fn import_never_modifies_the_source_or_creates_sidecars() {
    let (temp, path) = fixture(&Parts::default());
    let before_bytes = fs::read(&path).expect("source bytes");
    let mut permissions = fs::metadata(&path).expect("source metadata").permissions();
    let writable_permissions = permissions.clone();
    permissions.set_readonly(true);
    fs::set_permissions(&path, permissions).expect("make source read-only");
    let before_metadata = fs::metadata(&path).expect("read-only source metadata");
    let before_entries = directory_entries(temp.path());

    let result = read_docx(&path);
    let after_bytes = fs::read(&path).expect("source bytes after import");
    let after_metadata = fs::metadata(&path).expect("source metadata after import");
    let after_entries = directory_entries(temp.path());
    fs::set_permissions(&path, writable_permissions).expect("restore fixture permissions");

    result.expect("read-only source imports");
    assert_eq!(after_bytes, before_bytes);
    assert_eq!(after_metadata.len(), before_metadata.len());
    assert_eq!(
        after_metadata.modified().ok(),
        before_metadata.modified().ok()
    );
    assert_eq!(after_entries, before_entries);
}
