use super::{document_from_text, paragraph_count, PARAGRAPH_BYTES};
use crate::rich_content::{Document, DocumentBlock};

fn charged(text: &str) -> (Document, u64) {
    let mut total = 0;
    let document = document_from_text(text, |bytes| {
        total += bytes;
        Ok::<(), ()>(())
    })
    .unwrap();
    (document, total)
}

fn texts(document: &Document) -> Vec<&str> {
    document.sections[0]
        .blocks
        .iter()
        .map(|block| match block {
            DocumentBlock::Paragraph(paragraph) => paragraph.runs[0].text.as_str(),
            _ => panic!("expected a paragraph"),
        })
        .collect()
}

#[test]
fn the_charge_grows_in_step_with_the_text() {
    for part in ["a\n\n", "a\n", "a", "\n"] {
        let (_, small) = charged(&part.repeat(1_000));
        let (_, large) = charged(&part.repeat(8_000));
        assert!(small > 0);
        assert!(large <= 8 * small, "{small} then {large}");
    }
}

#[test]
fn the_charge_covers_every_paragraph_and_its_text() {
    let (document, bytes) = charged(&"a\n\n".repeat(1_000));
    assert_eq!(document.sections[0].blocks.len(), 1_000);
    assert_eq!(bytes, 1_000 * PARAGRAPH_BYTES + 6_000);
}

#[test]
fn a_refused_charge_ends_the_read() {
    assert_eq!(document_from_text("a", |_| Err("refused")), Err("refused"));
}

#[test]
fn paragraphs_are_counted_as_they_are_built() {
    for (text, expected) in [
        ("", vec![]),
        ("\n \n\t\n", vec![]),
        ("a", vec!["a"]),
        ("a\nb  \n\n\n c\r\nd\r\r e", vec!["a\nb", " c\nd", " e"]),
        ("\n\n a \n \n\u{1}\n\nb\n", vec![" a", "b"]),
    ] {
        let (document, bytes) = charged(text);
        assert_eq!(texts(&document), expected, "{text:?}");
        assert_eq!(bytes / PARAGRAPH_BYTES, expected.len() as u64, "{text:?}");
    }
    assert_eq!(paragraph_count("a\n\nb"), 2);
}
