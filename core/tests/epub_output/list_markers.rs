use super::support::*;
use iqleb_core::rich_content::{write_epub, DocumentBlock, ListItem, Paragraph};

fn item(number: u32, marker: &str) -> DocumentBlock {
    DocumentBlock::Paragraph(Paragraph {
        list: Some(ListItem {
            level: 0,
            number: Some(number),
            marker: marker.to_owned(),
        }),
        ..text_paragraph("x")
    })
}

#[test]
fn epub_chapters_keep_letter_markers_and_report_the_rest() {
    let document = document_of(vec![item(1, "a."), item(2, "b."), item(3, "2.3.")]);
    let mut package = build(&document);
    let name = package.chapters().remove(0);
    let chapter = package.text(&name);
    assert!(chapter.contains("<ol type=\"a\">"), "{chapter}");
    assert!(chapter.contains("<ol start=\"3\">"), "{chapter}");
    let report = write_epub(&document, "f", &|| false).unwrap();
    let reasons: Vec<_> = report
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.reason.as_ref().unwrap().id.as_str())
        .collect();
    assert_eq!(reasons, ["epub-write-list-marker-changed"]);
    assert!(report.diagnostics[0].message.contains("EPUB"));
}
