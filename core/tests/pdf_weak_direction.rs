use iqleb_core::rich_content::{pdf_to_docx, read_docx, DocumentBlock, TextDirection};
use iqleb_core::ConversionCancellation;
use tempfile::TempDir;

use super::pdf_to_docx_support::write_text_pdf;

fn directions(line: &str) -> (TextDirection, Option<TextDirection>) {
    let directory = TempDir::new().expect("directory");
    let destination = directory.path().join("direction.docx");
    let content = format!("BT /F1 12 Tf 72 720 Td ({line}) Tj ET");
    let source = write_text_pdf(&directory, "direction.pdf", content);
    pdf_to_docx(&source, &destination, &ConversionCancellation::new()).expect("converts");
    let document = read_docx(&destination).expect("reopens").document;
    let DocumentBlock::Paragraph(paragraph) = &document.sections[0].blocks[0] else {
        panic!("expected a paragraph");
    };
    let sorted = |text: &str| {
        let mut characters: Vec<char> = text.chars().collect();
        characters.sort_unstable();
        characters
    };
    assert_eq!(sorted(&paragraph.runs[0].text), sorted(line));
    (paragraph.style.direction, paragraph.runs[0].style.direction)
}

const LTR: (TextDirection, Option<TextDirection>) = (TextDirection::LeftToRight, None);
const RTL: (TextDirection, Option<TextDirection>) =
    (TextDirection::RightToLeft, Some(TextDirection::RightToLeft));

#[test]
fn weak_leading_characters_do_not_make_latin_text_right_to_left() {
    for line in [
        "\u{661} Report",
        "\u{660}\u{661}\u{662} Report",
        "\u{6f1} Report",
        "\u{60c} Report",
        "\u{5b0} Report",
        "\u{64b} Report",
        "\u{2067} Report",
        "\u{20ac}1,234.56 Report",
    ] {
        assert_eq!(directions(line), LTR, "{line:?}");
    }
}

#[test]
fn weak_leading_characters_defer_to_the_first_strong_character() {
    for line in [
        "\u{661} \u{645}\u{631}\u{62d}\u{628}\u{627}",
        "1,234.56 \u{645}\u{631}\u{62d}\u{628}\u{627}",
        "\u{60c} \u{5e9}\u{5dc}\u{5d5}\u{5dd}",
        "\u{5b0}\u{5e9}\u{5dc}\u{5d5}\u{5dd} Report",
        "(12) \u{5e9}\u{5dc}\u{5d5}\u{5dd} 12.5",
        "\u{647}\u{627}\u{62a}\u{641}: 555-0100",
    ] {
        assert_eq!(directions(line), RTL, "{line:?}");
    }
}

#[test]
fn strong_right_to_left_punctuation_and_letters_still_decide() {
    for line in [
        "\u{61f} Report",
        "\u{5be}\u{5e9} Report",
        "\u{5d0} 1",
        "\u{200f} Report",
    ] {
        assert_eq!(directions(line), RTL, "{line:?}");
    }
}

#[test]
fn a_line_of_only_weak_characters_keeps_the_default_direction() {
    for line in [
        "1,234.56",
        "2026-10-13",
        "+1 (555) 010-0100",
        "\u{661}\u{662}\u{663}",
        "\u{661}\u{66b}\u{662}\u{66c}\u{663}",
        "\u{60c}\u{5b0}",
    ] {
        assert_eq!(directions(line), LTR, "{line:?}");
    }
}

#[test]
fn latin_and_strong_text_directions_are_unchanged() {
    assert_eq!(directions("Hello 123"), LTR);
    assert_eq!(directions("Hello \u{645}\u{631}\u{62d}\u{628}\u{627}"), LTR);
    assert_eq!(directions("\u{645}\u{631}\u{62d}\u{628}\u{627} Hello"), RTL);
    assert_eq!(directions("\u{5e9}\u{5dc}\u{5d5}\u{5dd}"), RTL);
}
