use super::support::*;
use iqleb_core::rich_content::TextDirection;

#[test]
fn dir_attributes_and_arabic_text_set_paragraph_direction() {
    let document = read_book(&[
        "<div dir=\"rtl\"><p>123</p><p dir=\"ltr\">abc</p></div><p>\u{645}\u{631}\u{62d}\u{628}\u{627}</p><p>plain</p>",
    ]);
    let directions: Vec<_> = paragraphs(&document)
        .into_iter()
        .map(|paragraph| paragraph.style.direction)
        .collect();
    assert_eq!(
        directions,
        [
            TextDirection::RightToLeft,
            TextDirection::LeftToRight,
            TextDirection::RightToLeft,
            TextDirection::LeftToRight
        ]
    );
}

#[test]
fn a_right_to_left_book_gives_neutral_paragraphs_a_right_to_left_direction() {
    let (manifest, _) = chapter_manifest(1);
    let mut entries = book(&["<p>1234</p><p>abc</p>"]);
    entries[1] = entry(
        "OEBPS/content.opf",
        opf(
            "3.0",
            "<dc:title>\u{643}\u{62a}\u{627}\u{628}</dc:title><dc:language>ar</dc:language>",
            &manifest,
            "<spine page-progression-direction=\"rtl\"><itemref idref=\"c1\"/></spine>",
        ),
    );
    let document = read_entries(&entries).expect("read");
    let directions: Vec<_> = paragraphs(&document)
        .into_iter()
        .map(|paragraph| paragraph.style.direction)
        .collect();
    assert_eq!(
        directions,
        [TextDirection::RightToLeft, TextDirection::LeftToRight]
    );
    assert_eq!(document.metadata.language.as_deref(), Some("ar"));
}

fn neutral_direction(language: &str, progression: &str) -> TextDirection {
    let (manifest, _) = chapter_manifest(1);
    let mut entries = book(&["<p>1234</p>"]);
    entries[1] = entry(
        "OEBPS/content.opf",
        opf(
            "3.0",
            &format!("<dc:title>t</dc:title><dc:language>{language}</dc:language>"),
            &manifest,
            &format!("<spine{progression}><itemref idref=\"c1\"/></spine>"),
        ),
    );
    paragraphs(&read_entries(&entries).expect("read"))[0]
        .style
        .direction
}

#[test]
fn either_the_language_or_the_progression_direction_makes_a_book_right_to_left() {
    assert_eq!(neutral_direction("fa", ""), TextDirection::RightToLeft);
    assert_eq!(
        neutral_direction("en", " page-progression-direction=\"rtl\""),
        TextDirection::RightToLeft
    );
    assert_eq!(neutral_direction("en", ""), TextDirection::LeftToRight);
}
