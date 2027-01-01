use super::super::test_support::*;

fn drawn_out_of_order(tail_x: &str) -> Vec<u8> {
    font_pdf(
        &format!(
            "BT /F1 11 Tf 1 0 0 1 72 700 Tm (Plain) Tj 1 0 0 1 {tail_x} 700 Tm (words) Tj 1 0 0 1 96.5 700 Tm (mmmm) Tj ET"
        ),
        &[HELVETICA],
    )
}

#[test]
fn a_piece_drawn_before_the_piece_that_fills_the_gap_before_it_joins_the_line() {
    let text = converts(&drawn_out_of_order("136.2"));
    assert!(text.contains("Plainmmmm words"), "{text}");
}

#[test]
fn a_piece_drawn_before_the_piece_far_from_the_line_still_refuses() {
    assert!(refusal(&drawn_out_of_order("160")).contains("text sits side by side"));
}
