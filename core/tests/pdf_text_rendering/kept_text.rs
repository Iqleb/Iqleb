use super::support::*;
use crate::pdf_to_docx_support::docx_xml_of_pdf;
use iqleb_core::rich_content::{DiagnosticAction, FidelityImpact};

fn convert_error(bytes: &[u8]) -> String {
    docx_xml_of_pdf(bytes).expect_err("the PDF is refused")
}

#[test]
fn kept_text_in_an_unreadable_font_refuses_naming_the_font() {
    let scan =
        b"q 400 0 0 100 50 600 cm /Im1 Do Q BT /F1 12 Tf 3 Tr 60 700 Td (\\000A\\000B) Tj ET";
    let message = convert_error(&pdf(scan, &[GLYPHLESS], &[flate_image_object()]));
    assert!(message.contains("GlyphLessFont"), "{message}");
}

#[test]
fn kept_text_is_read_through_the_font_of_its_page() {
    let standard =
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /StandardEncoding >>";
    let result = convert_bytes(&pdf(
        b"q 400 0 0 100 50 600 cm /Im1 Do Q BT /F1 12 Tf 3 Tr 60 700 Td (don't `x') Tj ET",
        &[standard],
        &[flate_image_object()],
    ));
    assert_eq!(result.paragraphs, ["don\u{2019}t \u{2018}x\u{2019}"]);
}

#[test]
fn the_kept_warning_is_a_substitution_with_partial_content() {
    let result = convert_bytes(&pdf(
        b"q 400 0 0 100 50 600 cm /Im1 Do Q BT /F1 12 Tf 3 Tr 60 700 Td (words) Tj ET",
        &[HELVETICA],
        &[flate_image_object()],
    ));
    let warning = kept_warnings(&result)[0];
    assert_eq!(warning.action, DiagnosticAction::Substituted);
    assert_eq!(warning.fidelity_impact, FidelityImpact::PartialContent);
}
