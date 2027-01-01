use super::support::*;
use iqleb_core::rich_content::{DocumentBlock, HeadingLevel};

#[test]
fn spine_order_decides_chapter_order_with_a_page_break_between_documents() {
    let (manifest, _) = chapter_manifest(3);
    let spine = r#"<spine><itemref idref="c3"/><itemref idref="c1"/><itemref idref="c2"/></spine>"#;
    let mut entries = book(&[
        "<h1>One</h1><p>first</p>",
        "<h1>Two</h1><p>second</p>",
        "<h1>Three</h1><p>third</p>",
    ]);
    entries[1] = entry(
        "OEBPS/content.opf",
        opf("3.0", "<dc:title>Order</dc:title>", &manifest, spine),
    );
    let document = read_entries(&entries).expect("read");
    let kinds: Vec<_> = blocks(&document)
        .iter()
        .map(|block| match block {
            DocumentBlock::Paragraph(paragraph) => text(paragraph),
            DocumentBlock::PageBreak => "<break>".to_owned(),
            other => format!("{other:?}"),
        })
        .collect();
    assert_eq!(
        kinds,
        ["Three", "third", "<break>", "One", "first", "<break>", "Two", "second"]
    );
}

#[test]
fn headings_keep_their_levels_and_metadata_reaches_the_model() {
    let document = read_book(&["<h1>Title</h1><h2>Sub</h2><h6>Deep</h6><p>Body</p>"]);
    let headings: Vec<_> = paragraphs(&document)
        .into_iter()
        .map(|paragraph| paragraph.style.heading)
        .collect();
    assert_eq!(
        headings,
        [
            Some(HeadingLevel::Level1),
            Some(HeadingLevel::Level2),
            Some(HeadingLevel::Level6),
            None
        ]
    );
    assert_eq!(document.metadata.title.as_deref(), Some("Test Book"));
    assert_eq!(document.metadata.authors, ["A. Writer"]);
    assert_eq!(document.metadata.language.as_deref(), Some("en"));
}

#[test]
fn an_empty_content_document_adds_no_page_break() {
    let document = read_book(&["<p>one</p>", "<div></div>", "<p>two</p>"]);
    let breaks = blocks(&document)
        .iter()
        .filter(|block| matches!(block, DocumentBlock::PageBreak))
        .count();
    assert_eq!(breaks, 1);
    assert_eq!(paragraph_texts(&document), ["one", "two"]);
}

#[test]
fn epub_2_and_3_versions_both_read() {
    for version in ["2.0", "3.0", "3.2"] {
        let (manifest, spine) = chapter_manifest(1);
        let mut entries = book(&["<p>text</p>"]);
        entries[1] = entry(
            "OEBPS/content.opf",
            opf(version, "<dc:title>V</dc:title>", &manifest, &spine),
        );
        assert_eq!(
            paragraph_texts(&read_entries(&entries).expect(version)),
            ["text"]
        );
    }
}
