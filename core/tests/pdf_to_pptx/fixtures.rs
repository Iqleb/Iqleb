use crate::common::packages::zip_part;
use iqleb_core::rich_content::{ObjectContent, ParagraphAlignment, TextDirection};
use iqleb_core::{NoteKind, OutputFormat};

use super::super::pdf_to_docx_support::valid_jpeg;
use super::support::{deck, objects, pdf, source, text_of, Page, EMU_PER_POINT, LETTER};

const INSET_X: i64 = 91_440;
const INSET_Y: i64 = 45_720;

fn paragraph_of(
    object: &iqleb_core::rich_content::SlideObject,
) -> &iqleb_core::rich_content::SlideParagraph {
    let ObjectContent::Shape(shape) = &object.content else {
        panic!("expected a text box")
    };
    &shape.text.as_ref().expect("text").paragraphs[0]
}

#[test]
fn a_text_report_becomes_one_slide_per_page_with_positioned_text_in_reading_order() {
    let directory = tempfile::tempdir().unwrap();
    let page_one = "BT /F1 24 Tf 72 720 Td (Quarterly report) Tj ET BT /F1 12 Tf 72 690 Td (Revenue grew) Tj ET BT /F1 12 Tf 72 670 Td (Costs fell) Tj ET";
    let page_two = "BT /F1 12 Tf 72 720 Td (Appendix) Tj ET";
    let (presentation, report, _) = deck(
        directory.path(),
        &pdf(LETTER, &[Page::Content(page_one), Page::Content(page_two)]),
    );
    assert_eq!(presentation.slides.len(), 2);
    let size = presentation.slide_size.expect("slide size");
    assert_eq!(
        (size.width_emu, size.height_emu),
        (612 * EMU_PER_POINT, 792 * EMU_PER_POINT)
    );
    let first = objects(&presentation, 0);
    let texts: Vec<_> = first.iter().filter_map(|object| text_of(object)).collect();
    assert_eq!(texts, ["Quarterly report", "Revenue grew", "Costs fell"]);
    let title = first[0].frame.bounds.expect("bounds");
    assert_eq!(title.x_emu, 72 * EMU_PER_POINT - INSET_X);
    assert_eq!(title.y_emu, 48 * EMU_PER_POINT - INSET_Y);
    let sizes: Vec<_> = first
        .iter()
        .map(|object| {
            paragraph_of(object).paragraph.runs[0]
                .style
                .font_size_half_points
        })
        .collect();
    assert_eq!(sizes, [Some(48), Some(24), Some(24)]);
    assert!(
        first
            .iter()
            .all(|object| paragraph_of(object).paragraph.style.direction
                == TextDirection::LeftToRight)
    );
    assert_eq!(
        text_of(objects(&presentation, 1)[0]).as_deref(),
        Some("Appendix")
    );
    let document = report.document.expect("document report");
    assert_eq!(document.pages, Some(2));
    assert!(report
        .note_details
        .iter()
        .any(|detail| detail.kind == NoteKind::PdfSlidesPositioned));
    assert!(!report
        .note_details
        .iter()
        .any(|detail| detail.kind == NoteKind::PdfGraphicsNotReproduced));
}

#[test]
fn a_slide_deck_pdf_keeps_its_size_and_text_and_reports_vector_drawing_as_a_loss() {
    let directory = tempfile::tempdir().unwrap();
    let page = "100 100 400 200 re f BT /F1 40 Tf 80 450 Td (Roadmap) Tj ET";
    let bytes = pdf(
        "0 0 960 540",
        &[
            Page::Content(page),
            Page::Content(page),
            Page::Content(page),
        ],
    );
    let (presentation, report, _) = deck(directory.path(), &bytes);
    let size = presentation.slide_size.expect("slide size");
    assert_eq!((size.width_emu, size.height_emu), (12_192_000, 6_858_000));
    assert_eq!(presentation.slides.len(), 3);
    let graphics = report
        .note_details
        .iter()
        .find(|detail| detail.kind == NoteKind::PdfGraphicsNotReproduced)
        .expect("vector drawing is reported");
    assert!(graphics.kind.is_loss());
    assert_eq!(graphics.count, Some(3));
    for slide in 0..3 {
        assert_eq!(
            text_of(objects(&presentation, slide)[0]).as_deref(),
            Some("Roadmap")
        );
    }
}

#[test]
fn fail_on_loss_refuses_vector_drawing_before_anything_is_published() {
    let directory = tempfile::tempdir().unwrap();
    let page = "100 100 400 200 re f BT /F1 40 Tf 80 450 Td (Roadmap) Tj ET";
    let input = source(
        directory.path(),
        "deck.pdf",
        &pdf("0 0 960 540", &[Page::Content(page)]),
    );
    let output = directory.path().join("deck.pptx");
    let mut options = super::support::options();
    options.fail_on_loss = true;
    let error = iqleb_core::convert(&input, &output, &options, |_| {}).unwrap_err();
    assert_eq!(error.kind(), "fidelity-loss", "{error}");
    assert!(
        error.to_string().contains("pdfGraphicsNotReproduced"),
        "{error}"
    );
    assert!(!output.exists());
    let plain = "BT /F1 12 Tf 72 720 Td (Plain) Tj ET";
    let input = source(
        directory.path(),
        "plain.pdf",
        &pdf(LETTER, &[Page::Content(plain)]),
    );
    let output = directory.path().join("plain.pptx");
    iqleb_core::convert(&input, &output, &options, |_| {}).expect("no loss, no refusal");
    assert!(output.exists());
}

#[test]
fn a_scanned_page_becomes_a_full_page_picture() {
    let directory = tempfile::tempdir().unwrap();
    let bytes = pdf(
        LETTER,
        &[Page::ContentWithImage("q 612 0 0 792 0 0 cm /Im1 Do Q")],
    );
    let (presentation, report, _) = deck(directory.path(), &bytes);
    let found = objects(&presentation, 0);
    assert_eq!(found.len(), 1);
    let ObjectContent::Picture(image) = &found[0].content else {
        panic!("expected a picture")
    };
    let bounds = found[0].frame.bounds.expect("bounds");
    assert_eq!(
        (
            bounds.x_emu,
            bounds.y_emu,
            bounds.width_emu,
            bounds.height_emu
        ),
        (0, 0, 612 * EMU_PER_POINT, 792 * EMU_PER_POINT)
    );
    assert_eq!(presentation.media[&image.media].bytes, valid_jpeg());
    assert_eq!(report.document.expect("document report").fallback_pages, 1);
}

#[test]
fn a_picture_beside_text_keeps_its_position_and_size() {
    let directory = tempfile::tempdir().unwrap();
    let content = "BT /F1 12 Tf 72 720 Td (Caption) Tj ET q 100 0 0 100 72 500 cm /Im1 Do Q";
    let (presentation, _, _) = deck(
        directory.path(),
        &pdf(LETTER, &[Page::ContentWithImage(content)]),
    );
    let found = objects(&presentation, 0);
    let picture = found
        .iter()
        .find(|object| matches!(object.content, ObjectContent::Picture(_)))
        .expect("picture");
    let bounds = picture.frame.bounds.expect("bounds");
    assert_eq!(
        (
            bounds.x_emu,
            bounds.y_emu,
            bounds.width_emu,
            bounds.height_emu
        ),
        (
            72 * EMU_PER_POINT,
            192 * EMU_PER_POINT,
            100 * EMU_PER_POINT,
            100 * EMU_PER_POINT
        )
    );
    assert!(found
        .iter()
        .any(|object| text_of(object).as_deref() == Some("Caption")));
}

#[test]
fn an_arabic_page_keeps_logical_text_right_to_left_direction_and_right_alignment() {
    let directory = tempfile::tempdir().unwrap();
    let line =
        "\u{645}\u{631}\u{62d}\u{628}\u{627} \u{628}\u{627}\u{644}\u{639}\u{627}\u{644}\u{645}";
    let content = format!("BT /F1 14 Tf 400 700 Td ({line}) Tj ET");
    let (presentation, _, output) =
        deck(directory.path(), &pdf(LETTER, &[Page::Content(&content)]));
    let found = objects(&presentation, 0);
    let paragraph = paragraph_of(found[0]);
    assert_eq!(
        paragraph.paragraph.style.direction,
        TextDirection::RightToLeft
    );
    assert_eq!(
        paragraph.paragraph.style.alignment,
        ParagraphAlignment::Start
    );
    let sorted = |text: &str| {
        let mut characters: Vec<char> = text.chars().collect();
        characters.sort_unstable();
        characters
    };
    assert_eq!(sorted(&text_of(found[0]).unwrap()), sorted(line));
    let xml = zip_part(&output, "ppt/slides/slide1.xml");
    assert!(
        xml.contains("rtl=\"1\"") && xml.contains("algn=\"r\""),
        "{xml}"
    );
    let bounds = found[0].frame.bounds.unwrap();
    assert!(bounds.x_emu + bounds.width_emu > 400 * EMU_PER_POINT);
    assert_eq!(OutputFormat::Pptx.extension(), "pptx");
}

#[test]
fn a_picture_whose_bytes_are_not_an_image_is_left_out_with_a_note_instead_of_refusing() {
    let directory = tempfile::tempdir().unwrap();
    let mut bytes = pdf(
        LETTER,
        &[Page::ContentWithImage(
            "BT /F1 12 Tf 72 720 Td (Caption) Tj ET q 100 0 0 100 72 500 cm /Im1 Do Q",
        )],
    );
    let valid = valid_jpeg();
    let start = bytes
        .windows(valid.len())
        .position(|window| window == valid)
        .unwrap();
    bytes[start] = 0;
    let (presentation, report, _) = deck(directory.path(), &bytes);
    assert_eq!(objects(&presentation, 0).len(), 1);
    let diagnostics = report.document.expect("document report").diagnostics;
    assert!(diagnostics
        .iter()
        .any(|diagnostic| diagnostic.construct == "picture format"));
}
