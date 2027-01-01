use super::super::test_support::*;
use super::fixtures::*;

fn spaced_line(space: &str) -> Vec<u8> {
    font_pdf(
        &format!(
            "BT /F1 12 Tf 1 0 0 1 72 700 Tm (Hello) Tj /F2 12 Tf 1 0 0 1 {space} 700 Tm ( ) Tj /F1 12 Tf 1 0 0 1 72 650 Tm (Below) Tj ET"
        ),
        &[HELVETICA, COURIER],
    )
}

#[test]
fn a_whitespace_piece_in_another_font_does_not_make_a_line_side_by_side() {
    for space in ["200", "300", "500"] {
        let text = converts(&spaced_line(space));
        assert!(text.contains("\"Hello"), "{space}: {text}");
        assert!(text.contains("\"Below\""), "{space}: {text}");
    }
}

#[test]
fn a_visible_piece_far_from_the_line_still_refuses() {
    let data = font_pdf(
        "BT /F1 12 Tf 1 0 0 1 72 700 Tm (Hello) Tj /F2 12 Tf 1 0 0 1 300 700 Tm (x) Tj ET",
        &[HELVETICA, COURIER],
    );
    assert!(refusal(&data).contains("text sits side by side"));
}
