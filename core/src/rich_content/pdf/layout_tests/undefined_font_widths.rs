use super::super::test_support::*;
use super::super::*;

fn undefined_font_page(next_x: f64) -> String {
    let content =
        format!("BT /F9 12 Tf 1 0 0 1 72 700 Tm (Aé€) Tj 1 0 0 1 {next_x} 700 Tm (World) Tj ET");
    converts(&font_pdf(&content, &[]))
}

#[test]
fn utf8_text_under_an_undefined_font_measures_one_advance_per_character() {
    let joined = undefined_font_page(72.0 + 18.0);
    assert!(joined.contains("\"Aé€World\""), "{joined}");
    let spaced = undefined_font_page(72.0 + 18.0 + 2.4);
    assert!(spaced.contains("\"Aé€ World\""), "{spaced}");
}

#[test]
fn a_font_with_a_dictionary_keeps_one_estimated_advance_per_code() {
    assert_eq!(FontWidths::Estimate.advance_em("A\u{C3}\u{A9}"), 1500.0);
}

#[test]
fn only_utf8_continuation_bytes_add_no_advance_under_an_undefined_font() {
    assert_eq!(
        FontWidths::Utf8Estimate.advance_em("\u{7F}\u{D0}\u{80}\u{C2}\u{BF}"),
        1500.0
    );
}
