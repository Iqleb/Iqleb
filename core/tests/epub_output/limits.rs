use std::cell::Cell;

use super::support::*;
use iqleb_core::rich_content::{write_epub, EpubWriteError, HeadingLevel, MAX_EPUB_CHAPTERS};

#[test]
fn too_many_chapters_are_refused() {
    let blocks = (0..=MAX_EPUB_CHAPTERS)
        .flat_map(|index| {
            [
                heading(HeadingLevel::Level1, &format!("Chapter {index}")),
                paragraph("text"),
            ]
        })
        .collect();
    let error = write_epub(&document_of(blocks), "t", &|| false).unwrap_err();
    assert_eq!(
        error,
        EpubWriteError::LimitExceeded {
            limit: MAX_EPUB_CHAPTERS,
            unit: "chapter"
        }
    );
    assert_eq!(error.kind(), "limit-exceeded");
}

#[test]
fn exactly_the_chapter_limit_is_accepted() {
    let blocks = (0..MAX_EPUB_CHAPTERS)
        .map(|index| heading(HeadingLevel::Level1, &format!("Chapter {index}")))
        .collect();
    let report = write_epub(&document_of(blocks), "t", &|| false).unwrap();
    assert_eq!(
        Package::open(report.bytes).chapters().len(),
        MAX_EPUB_CHAPTERS
    );
}

#[test]
fn cancellation_stops_the_writer() {
    let blocks = (0..50).map(|_| paragraph("text")).collect();
    let polls = Cell::new(0);
    let error = write_epub(&document_of(blocks), "t", &|| {
        polls.set(polls.get() + 1);
        polls.get() > 10
    })
    .unwrap_err();
    assert_eq!(error, EpubWriteError::Cancelled);
    assert_eq!(error.kind(), "cancelled");
}

#[test]
fn a_document_the_model_rejects_is_refused() {
    let (mut document, _) = with_media(document_of(Vec::new()), "m", "image/png", vec![1]);
    document.sections[0].blocks = vec![image_block(
        &iqleb_core::rich_content::MediaId("missing".to_owned()),
        "x",
    )];
    let error = write_epub(&document, "t", &|| false).unwrap_err();
    assert_eq!(error.kind(), "invalid-document");
}
