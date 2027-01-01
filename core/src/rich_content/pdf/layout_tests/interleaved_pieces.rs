use super::super::test_support::*;
use super::fixtures::assert_side_by_side;

const HELLO: &str = "BT /F1 12 Tf 1 0 0 1 72 700 Tm (Hello) Tj ET ";
const WORLD: &str = "BT 1 0 0 1 103.336 700 Tm (world) Tj ET";

fn page(between: &str, rest: &str) -> Vec<u8> {
    font_pdf(&format!("{HELLO}{between}{rest}"), &[HELVETICA])
}

#[test]
fn a_piece_that_continues_a_line_joins_it_across_text_drawn_in_between() {
    for between in [
        "q BT /F1 24 Tf 1 0 0 1 300 600 Tm (Big) Tj ET Q ",
        "BT /F1 24 Tf 1 0 0 1 300 600 Tm (Big) Tj ET BT /F1 12 Tf 1 0 0 1 300 500 Tm (Mid) Tj ET ",
    ] {
        let text = converts(&page(between, WORLD));
        let world = text
            .find("\"Hello world\"")
            .unwrap_or_else(|| panic!("{text}"));
        assert!(text[world..].contains("\"Big\""), "{text}");
    }
}

#[test]
fn pieces_after_a_joined_piece_keep_joining_the_same_line() {
    let between = "BT /F1 24 Tf 1 0 0 1 300 600 Tm (Big) Tj ET BT /F1 12 Tf 1 0 0 1 103.336 700 Tm (x) Tj ET ";
    let text = converts(&page(between, "BT 1 0 0 1 109.336 700 Tm (y) Tj ET"));
    assert!(text.contains("\"Hello xy\""), "{text}");
}

#[test]
fn a_piece_far_from_the_end_of_the_line_still_refuses() {
    assert_side_by_side(&page(
        "BT /F1 24 Tf 1 0 0 1 300 600 Tm (Big) Tj ET ",
        "BT /F1 12 Tf 1 0 0 1 200 700 Tm (world) Tj ET",
    ));
}

#[test]
fn a_piece_that_overlaps_the_end_of_the_line_still_refuses() {
    assert_side_by_side(&page(
        "BT /F1 24 Tf 1 0 0 1 300 600 Tm (Big) Tj ET ",
        "BT /F1 12 Tf 1 0 0 1 90 700 Tm (world) Tj ET",
    ));
}

#[test]
fn a_raised_piece_after_text_in_between_still_refuses() {
    assert_side_by_side(&page(
        "BT /F1 24 Tf 1 0 0 1 300 600 Tm (Big) Tj ET ",
        "BT /F1 12 Tf 1 0 0 1 103.336 705 Tm (world) Tj ET",
    ));
}

#[test]
fn text_on_the_same_baseline_beyond_the_piece_still_refuses() {
    assert_side_by_side(&page(
        "BT /F1 12 Tf 1 0 0 1 400 700 Tm (right) Tj ET ",
        WORLD,
    ));
}

#[test]
fn a_joined_piece_that_starts_at_the_end_of_the_line_adds_no_space() {
    let between = "BT /F1 24 Tf 1 0 0 1 300 600 Tm (Big) Tj ET ";
    let text = converts(&page(
        between,
        "BT /F1 12 Tf 1 0 0 1 99.336 700 Tm (world) Tj ET",
    ));
    assert!(text.contains("\"Helloworld\""), "{text}");
}
