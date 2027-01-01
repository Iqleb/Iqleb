use iqleb_core::rich_content::{ObjectContent, TextDirection};

use super::support::{deck, objects, pdf, text_of, Page, LETTER};

fn drawn(word: &str) -> String {
    word.chars().rev().collect()
}

fn line(drawn: &str) -> (Option<String>, TextDirection, String) {
    let directory = tempfile::tempdir().unwrap();
    let content = format!("BT /F1 14 Tf 300 700 Td ({drawn}) Tj ET");
    let (presentation, _, output) =
        deck(directory.path(), &pdf(LETTER, &[Page::Content(&content)]));
    let found = objects(&presentation, 0);
    assert_eq!(found.len(), 1);
    let ObjectContent::Shape(shape) = &found[0].content else {
        panic!("expected a text box")
    };
    let direction = shape.text.as_ref().unwrap().paragraphs[0]
        .paragraph
        .style
        .direction;
    let mut archive = zip::ZipArchive::new(std::fs::File::open(output).unwrap()).unwrap();
    let mut xml = String::new();
    std::io::Read::read_to_string(
        &mut archive.by_name("ppt/slides/slide1.xml").unwrap(),
        &mut xml,
    )
    .unwrap();
    (text_of(found[0]), direction, xml)
}

#[test]
fn a_hebrew_line_has_its_text_in_logical_order_and_runs_right_to_left() {
    let (text, direction, xml) = line(&drawn("שלום עולם"));
    assert_eq!(text.as_deref(), Some("שלום עולם"));
    assert_eq!(direction, TextDirection::RightToLeft);
    assert!(xml.contains("rtl=\"1\""), "{xml}");
}

#[test]
fn a_latin_name_inside_a_hebrew_line_keeps_its_letters_and_its_place() {
    let (text, direction, xml) = line(&format!("{} Iqleb {}", drawn("חדשה"), drawn("גרסה")));
    assert_eq!(text.as_deref(), Some("גרסה Iqleb חדשה"));
    assert_eq!(direction, TextDirection::RightToLeft);
    assert!(xml.contains("rtl=\"1\""), "{xml}");
}

#[test]
fn a_hebrew_word_inside_a_latin_line_keeps_the_line_left_to_right() {
    let (text, direction, xml) = line(&format!("The word {} means peace", drawn("שלום")));
    assert_eq!(text.as_deref(), Some("The word שלום means peace"));
    assert_eq!(direction, TextDirection::LeftToRight);
    assert!(!xml.contains("rtl=\"1\""), "{xml}");
}
