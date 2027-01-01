use iqleb_core::rich_content::{ObjectContent, UnsupportedKind};

use super::support::*;

fn page_texts(bytes: &[u8]) -> Vec<String> {
    let directory = tempfile::tempdir().expect("directory");
    let path = directory.path().join("slides.pdf");
    std::fs::write(&path, bytes).expect("write");
    crate::common::rich::page_texts(&path)
}

fn lines(
    paragraphs: Vec<iqleb_core::rich_content::SlideParagraph>,
) -> iqleb_core::rich_content::SlideElement {
    text_box(bounds(40.0, 40.0, 640.0, 300.0), paragraphs)
}

#[test]
fn each_slide_is_a_page_the_size_of_the_slide() {
    let presentation = deck(vec![vec![], vec![]]);
    let bytes = pdf_bytes(&scene(&presentation));
    let text = String::from_utf8_lossy(&bytes);
    assert!(bytes.starts_with(b"%PDF-1.7"));
    assert_eq!(text.matches("/Type /Page ").count(), 2);
    assert!(text.contains("/MediaBox [0 0 720 405]"));
}

#[test]
fn latin_text_extracts_back_in_logical_order_per_slide() {
    let presentation = deck(vec![
        vec![lines(vec![plain("First slide"), plain("Second paragraph")])],
        vec![lines(vec![plain("Another slide")])],
    ]);
    let texts = page_texts(&pdf_bytes(&scene(&presentation)));
    assert_eq!(
        texts,
        vec!["First slide\nSecond paragraph", "Another slide"]
    );
}

#[test]
fn a_wrapped_paragraph_extracts_as_the_authored_words() {
    let sentence = "The quick brown fox jumps over the lazy dog and keeps running across the field until the box is full and then it keeps going.";
    let presentation = one_slide(vec![text_box(
        bounds(40.0, 40.0, 300.0, 300.0),
        vec![plain(sentence)],
    )]);
    let texts = page_texts(&pdf_bytes(&scene(&presentation)));
    assert_eq!(
        texts[0].split_whitespace().collect::<Vec<_>>().join(" "),
        sentence
    );
}

#[test]
fn arabic_extracts_in_logical_order() {
    let arabic = "السلام عليكم ورحمة الله";
    let presentation = one_slide(vec![lines(vec![right_to_left(plain(arabic))])]);
    let texts = page_texts(&pdf_bytes(&scene(&presentation)));
    assert_eq!(texts[0], arabic);
}

#[test]
fn hebrew_extracts_in_logical_order() {
    let hebrew = "שלום עולם זהו מצגת";
    let presentation = one_slide(vec![lines(vec![right_to_left(plain(hebrew))])]);
    let texts = page_texts(&pdf_bytes(&scene(&presentation)));
    assert_eq!(texts[0], hebrew);
}

#[test]
fn mixed_direction_text_keeps_the_typed_order() {
    let mixed = "Iqleb שלום 2026 مرحبا end";
    let presentation = one_slide(vec![lines(vec![plain(mixed)])]);
    let texts = page_texts(&pdf_bytes(&scene(&presentation)));
    assert_eq!(texts[0], mixed);
}

#[test]
fn ligatures_extract_as_letters() {
    let text = "office affine fluffy";
    let presentation = one_slide(vec![lines(vec![plain(text)])]);
    let texts = page_texts(&pdf_bytes(&scene(&presentation)));
    assert_eq!(texts[0], text);
}

#[test]
fn combining_marks_stay_with_their_base_characters() {
    let text = "e\u{301} \u{5E9}\u{5C1}";
    let presentation = one_slide(vec![lines(vec![plain(text)])]);
    let scene = scene(&presentation);
    assert_eq!(
        drawn_text(&scene, 0)
            .chars()
            .filter(|c| !c.is_whitespace())
            .count(),
        4
    );
    assert_eq!(scene.report.missing_glyphs.count, 0);
    assert!(pdf_bytes(&scene).starts_with(b"%PDF"));
}

#[test]
fn bold_and_italic_faces_are_embedded_as_subset_fonts() {
    let presentation = one_slide(vec![lines(vec![paragraph(vec![
        styled("plain ", Some("Calibri"), 20.0, false, false),
        styled("bold ", Some("Calibri"), 20.0, true, false),
        styled("italic", Some("Arial"), 20.0, false, true),
    ])])]);
    let bytes = pdf_bytes(&scene(&presentation));
    let text = String::from_utf8_lossy(&bytes);
    for name in ["Carlito-Regular", "Carlito-Bold", "Arimo-Italic"] {
        assert!(text.contains(name), "{name}");
    }
    assert!(!text.contains("Carlito-Italic"));
}

#[test]
fn a_picture_becomes_an_image_object_once_however_often_it_is_placed() {
    let mut presentation = one_slide(vec![]);
    let image = picture(
        &mut presentation,
        "p.png",
        png(4, 4, |_, _| [255, 0, 0, 255]),
        "image/png",
    );
    for x in [10.0, 200.0, 400.0] {
        presentation.slides[0].elements.push(object(
            Some(bounds(x, 10.0, 100.0, 100.0)),
            ObjectContent::Picture(image.clone()),
        ));
    }
    let scene = scene(&presentation);
    let placed = scene.pages[0]
        .ops
        .iter()
        .filter(|op| matches!(op, iqleb_core::slide_render::Op::Image(_)))
        .count();
    assert_eq!(placed, 3);
    let bytes = pdf_bytes(&scene);
    assert_eq!(
        String::from_utf8_lossy(&bytes)
            .matches("/Subtype /Image")
            .count(),
        1
    );
}

#[test]
fn a_translucent_picture_gets_a_soft_mask() {
    let mut presentation = one_slide(vec![]);
    let image = picture(
        &mut presentation,
        "p.png",
        png(4, 4, |_, _| [255, 0, 0, 128]),
        "image/png",
    );
    presentation.slides[0].elements.push(object(
        Some(bounds(10.0, 10.0, 100.0, 100.0)),
        ObjectContent::Picture(image),
    ));
    let bytes = pdf_bytes(&scene(&presentation));
    assert!(String::from_utf8_lossy(&bytes).contains("/SMask"));
}

#[test]
fn unsupported_objects_keep_their_label_extractable() {
    let presentation = one_slide(vec![unsupported(
        bounds(10.0, 10.0, 200.0, 100.0),
        UnsupportedKind::SmartArt,
    )]);
    let texts = page_texts(&pdf_bytes(&scene(&presentation)));
    assert_eq!(texts[0], "smartart");
}

#[test]
fn characters_without_a_glyph_print_a_box_and_map_to_the_replacement_character() {
    let presentation = one_slide(vec![lines(vec![plain("a漢b")])]);
    let scene = scene(&presentation);
    assert_eq!(scene.report.missing_glyphs.count, 1);
    let texts = page_texts(&pdf_bytes(&scene));
    assert_eq!(texts[0], "a\u{FFFD}b");
}

#[test]
fn an_empty_deck_still_writes_a_valid_pdf() {
    let presentation = deck(vec![]);
    let bytes = pdf_bytes(&scene(&presentation));
    assert!(bytes.ends_with(b"%%EOF\n"));
}
