use super::super::test_support::*;
use super::fixtures::*;

fn lifted_pieces(big: f64, small: f64, lift: f64) -> Vec<u8> {
    let x = 72.0 + 0.6 * big * 5.0;
    let end = x + 0.6 * small;
    font_pdf(
        &format!(
            "BT /F1 {big} Tf 1 0 0 1 72 700 Tm (AAAAA) Tj /F1 {small} Tf 1 0 0 1 {x} {y} Tm (B) Tj /F1 {big} Tf 1 0 0 1 {end} 700 Tm (CC) Tj ET",
            y = 700.0 + lift
        ),
        &[COURIER],
    )
}

#[test]
fn a_raised_piece_that_continues_the_line_refuses_whatever_its_rise() {
    for rise in [2.0, 3.0, 4.0, 5.0, 6.0] {
        assert_side_by_side(&font_pdf(
            &format!(
                "BT /F1 12 Tf 1 0 0 1 72 700 Tm (x) Tj /F1 8 Tf 1 0 0 1 79.3 {y} Tm (2) Tj /F1 12 Tf 1 0 0 1 84 700 Tm ( end) Tj ET",
                y = 700.0 + rise
            ),
            &[HELVETICA],
        ));
    }
}

#[test]
fn a_superscript_far_from_the_line_start_still_refuses() {
    assert_side_by_side(&font_pdf(
        "BT /F1 12 Tf 1 0 0 1 72 700 Tm (See note) Tj /F1 8 Tf 1 0 0 1 117 705 Tm (1) Tj /F1 12 Tf 1 0 0 1 72 686 Tm (Second line of text) Tj ET",
        &[HELVETICA],
    ));
}

#[test]
fn a_size_change_within_the_lift_of_a_producer_reads_as_one_line() {
    for (big, small) in [
        (12.0, 11.0),
        (12.0, 10.0),
        (12.0, 9.0),
        (12.0, 8.0),
        (14.0, 10.0),
        (16.0, 12.0),
        (11.0, 9.0),
        (10.0, 8.0),
        (10.0, 7.0),
        (24.0, 12.0),
        (18.0, 14.0),
    ] {
        let lift = 0.3 * (big - small);
        let text = converts(&lifted_pieces(big, small, lift));
        assert!(text.contains("\"AAAAABCC\""), "{big}/{small}: {text}");
    }
}

#[test]
fn a_piece_raised_beyond_the_lift_of_a_producer_refuses() {
    for (big, small) in [(12.0, 8.0), (14.0, 10.0), (24.0, 12.0), (10.0, 7.0)] {
        let lift = 0.3 * (big - small) + 0.05 * big + 0.5;
        assert_side_by_side(&lifted_pieces(big, small, lift));
    }
}

#[test]
fn a_piece_on_the_baseline_or_within_a_tenth_of_an_em_still_joins() {
    for lift in [0.0, 0.5, 1.0] {
        let text = converts(&lifted_pieces(12.0, 12.0, lift));
        assert!(text.contains("\"AAAAABCC\""), "{lift}: {text}");
    }
}

#[test]
fn a_next_line_that_starts_where_the_last_one_ends_is_not_a_superscript() {
    let data = font_pdf(
        "BT /F1 12 Tf 1 0 0 1 72 700 Tm (AAAAA) Tj 1 0 0 1 108 688 Tm (BBBBB) Tj ET",
        &[COURIER],
    );
    let text = converts(&data);
    assert!(text.contains("AAAAA") && text.contains("BBBBB"), "{text}");
}

#[test]
fn strings_shown_in_sequence_ignore_a_translation_between_them() {
    let data = font_pdf(
        "BT /F1 12 Tf 1 0 0 1 72 700 Tm (AAAAA) Tj 1 0 0 1 0 5 cm (BBBBB) Tj ET",
        &[COURIER],
    );
    let text = converts(&data);
    assert!(text.contains("AAAAABBBBB"), "{text}");
}

#[test]
fn the_baseline_tolerance_of_a_tenth_of_an_em_is_inclusive() {
    let text = converts(&lifted_pieces(10.0, 10.0, 1.0));
    assert!(text.contains("\"AAAAABCC\""), "{text}");
    assert_side_by_side(&lifted_pieces(10.0, 10.0, 1.0625));
}
