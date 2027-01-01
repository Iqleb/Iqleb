use std::fs;

use super::support::*;
use iqleb_core::rich_content::{read_epub, DocumentBlock, HeadingLevel};
use tempfile::TempDir;

fn reread(blocks: Vec<DocumentBlock>) -> Vec<(Option<HeadingLevel>, String)> {
    let directory = TempDir::new().unwrap();
    let path = directory.path().join("book.epub");
    fs::write(&path, build_bytes(&document_of(blocks))).unwrap();
    let imported = read_epub(&path).expect("the written EPUB reads back");
    imported
        .document
        .sections
        .iter()
        .flat_map(|section| &section.blocks)
        .filter_map(|block| match block {
            DocumentBlock::Paragraph(paragraph) => Some((
                paragraph.style.heading,
                paragraph.runs.iter().map(|run| run.text.as_str()).collect(),
            )),
            _ => None,
        })
        .collect()
}

#[test]
fn headings_and_text_survive_the_round_trip() {
    let read = reread(vec![
        heading(HeadingLevel::Level1, "One"),
        paragraph("alpha"),
        heading(HeadingLevel::Level2, "One point one"),
        paragraph("beta"),
        heading(HeadingLevel::Level1, "Two"),
        paragraph("gamma"),
    ]);
    let expected = [
        (Some(HeadingLevel::Level1), "One"),
        (None, "alpha"),
        (Some(HeadingLevel::Level2), "One point one"),
        (None, "beta"),
        (Some(HeadingLevel::Level1), "Two"),
        (None, "gamma"),
    ];
    assert_eq!(read.len(), expected.len(), "{read:?}");
    for (got, want) in read.iter().zip(expected) {
        assert_eq!((got.0, got.1.as_str()), want);
    }
}

#[test]
fn arabic_and_hebrew_text_survive_the_round_trip() {
    let read = reread(vec![
        heading(HeadingLevel::Level1, "عنوان"),
        right_to_left("مرحبا بالعالم"),
        right_to_left("שלום עולם"),
    ]);
    let texts: Vec<&str> = read.iter().map(|(_, text)| text.as_str()).collect();
    assert_eq!(texts, ["عنوان", "مرحبا بالعالم", "שלום עולם"]);
}

#[test]
fn a_book_without_headings_round_trips_its_paragraphs() {
    let read = reread(vec![paragraph("one"), paragraph("two")]);
    let texts: Vec<&str> = read.iter().map(|(_, text)| text.as_str()).collect();
    assert_eq!(texts, ["one", "two"]);
}
