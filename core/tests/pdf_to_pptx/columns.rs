use super::support::{deck, objects, pdf, source, text_of, Page, EMU_PER_POINT, LETTER};
use crate::common::options::options_for;

const INSET_X: i64 = 91_440;

fn texts(content: &str) -> Vec<String> {
    let directory = tempfile::tempdir().unwrap();
    let (presentation, _, _) = deck(directory.path(), &pdf(LETTER, &[Page::Content(content)]));
    objects(&presentation, 0)
        .iter()
        .filter_map(|object| text_of(object))
        .collect()
}

#[test]
fn two_columns_become_separate_boxes_left_column_first() {
    let directory = tempfile::tempdir().unwrap();
    let content = "BT /F1 12 Tf 72 700 Td (L1) Tj ET BT /F1 12 Tf 320 690 Td (R1) Tj ET \
                   BT /F1 12 Tf 72 680 Td (L2) Tj ET BT /F1 12 Tf 320 670 Td (R2) Tj ET \
                   BT /F1 12 Tf 72 660 Td (L3) Tj ET BT /F1 12 Tf 320 650 Td (R3) Tj ET";
    let (presentation, report, _) = deck(directory.path(), &pdf(LETTER, &[Page::Content(content)]));
    let boxes = objects(&presentation, 0);
    let order: Vec<_> = boxes.iter().filter_map(|object| text_of(object)).collect();
    assert_eq!(order, ["L1", "L2", "L3", "R1", "R2", "R3"]);
    assert_eq!(
        boxes[0].frame.bounds.expect("bounds").x_emu,
        72 * EMU_PER_POINT - INSET_X
    );
    assert_eq!(
        boxes[3].frame.bounds.expect("bounds").x_emu,
        320 * EMU_PER_POINT - INSET_X
    );
    assert!(report.document.is_some());
}

#[test]
fn a_heading_across_both_columns_comes_first_and_columns_follow() {
    let content = "BT /F1 18 Tf 72 740 Td (A heading that runs across both of the columns) Tj ET \
                   BT /F1 12 Tf 72 700 Td (L1) Tj ET BT /F1 12 Tf 320 700 Td (R1) Tj ET \
                   BT /F1 12 Tf 72 680 Td (L2) Tj ET BT /F1 12 Tf 320 680 Td (R2) Tj ET";
    assert_eq!(
        texts(content),
        [
            "A heading that runs across both of the columns",
            "L1",
            "L2",
            "R1",
            "R2"
        ]
    );
}

#[test]
fn a_full_width_line_between_column_blocks_separates_them() {
    let content = "BT /F1 12 Tf 72 700 Td (L1) Tj ET BT /F1 12 Tf 320 700 Td (R1) Tj ET \
                   BT /F1 18 Tf 72 650 Td (A divider line that runs across both columns) Tj ET \
                   BT /F1 12 Tf 72 600 Td (L2) Tj ET BT /F1 12 Tf 320 600 Td (R2) Tj ET";
    assert_eq!(
        texts(content),
        [
            "L1",
            "R1",
            "A divider line that runs across both columns",
            "L2",
            "R2"
        ]
    );
}

#[test]
fn a_raised_piece_inside_a_line_becomes_its_own_box_instead_of_refusing() {
    let content = "BT /F1 12 Tf 1 0 0 1 72 700 Tm (x) Tj /F1 8 Tf 1 0 0 1 79.3 704 Tm (2) Tj /F1 12 Tf 1 0 0 1 84 700 Tm ( end) Tj ET";
    let found = texts(content);
    assert!(found.iter().any(|text| text == "2"), "{found:?}");
    assert!(
        found
            .iter()
            .any(|text| text.starts_with('x') && text.ends_with("end")),
        "{found:?}"
    );
}

fn courier_heading_then_columns(heading_characters: usize) -> Vec<String> {
    let directory = tempfile::tempdir().unwrap();
    let content = format!(
        "BT /F1 10 Tf 72 740 Td ({}) Tj ET BT /F1 12 Tf 72 700 Td (L1) Tj ET BT /F1 12 Tf 320 700 Td (R1) Tj ET \
         BT /F1 12 Tf 72 680 Td (L2) Tj ET BT /F1 12 Tf 320 680 Td (R2) Tj ET",
        "H".repeat(heading_characters)
    );
    let resources = "/Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Courier >> >>";
    let bytes = pdf(LETTER, &[Page::Resourced(&content, resources)]);
    let (presentation, _, _) = deck(directory.path(), &bytes);
    objects(&presentation, 0)
        .iter()
        .filter_map(|object| text_of(object))
        .skip(1)
        .collect()
}

#[test]
fn a_line_exactly_half_the_page_wide_does_not_separate_column_blocks() {
    assert_eq!(courier_heading_then_columns(51), ["L1", "R1", "L2", "R2"]);
}

#[test]
fn a_line_wider_than_half_the_page_separates_column_blocks() {
    assert_eq!(courier_heading_then_columns(52), ["L1", "L2", "R1", "R2"]);
}

#[test]
fn the_other_routes_still_refuse_columns() {
    let directory = tempfile::tempdir().unwrap();
    let content = "BT /F1 12 Tf 72 700 Td (left) Tj ET BT /F1 12 Tf 320 700 Td (right) Tj ET";
    let input = source(
        directory.path(),
        "article.pdf",
        &pdf(LETTER, &[Page::Content(content)]),
    );
    let output = directory.path().join("article.docx");
    let error = iqleb_core::convert(
        &input,
        &output,
        &options_for(iqleb_core::OutputFormat::Docx),
        |_| {},
    )
    .unwrap_err();
    assert!(error.to_string().contains("side by side"), "{error}");
}
