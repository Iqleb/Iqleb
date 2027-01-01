use super::support::*;
use crate::pdf_to_docx_support::docx_xml_of_pdf;
use iqleb_core::rich_content::DiagnosticAction;

fn form_object(content: &str) -> Vec<u8> {
    format!(
        "<< /Type /XObject /Subtype /Form /BBox [0 0 612 792] /Resources << /Font << /F1 10 0 R >> >> /Length {} >>\nstream\n{content}\nendstream",
        content.len()
    )
    .into_bytes()
}

#[test]
fn the_issue_page_keeps_both_visible_lines_and_warns_once() {
    let result = converted("BT /F1 12 Tf 72 700 Td (Visible line) Tj ET BT /F1 12 Tf 3 Tr 72 680 Td (Invisible line, Tr 3) Tj ET BT /F1 12 Tf 0 Tr 72 660 Td (Visible again) Tj ET");
    assert_eq!(result.paragraphs, ["Visible line", "Visible again"]);
    let warnings = invisible_warnings(&result);
    assert_eq!(warnings.len(), 1, "{:?}", result.diagnostics);
    assert_eq!(warnings[0].action, DiagnosticAction::Omitted);
    assert_eq!(warnings[0].location.page, Some(1));
    assert_eq!(
        warnings[0].message,
        "1 PDF text run, on page 1, drawn in an invisible text rendering mode (3 or 7, the layer OCR software adds over a scan) was omitted."
    );
}

#[test]
fn the_rendering_mode_persists_past_et_until_reset() {
    let result = converted("BT /F1 12 Tf 72 700 Td (one) Tj 3 Tr ET BT /F1 12 Tf 72 680 Td (two) Tj ET BT 72 660 Td (three) Tj 0 Tr (four) Tj ET");
    assert_eq!(result.paragraphs, ["one", "four"]);
}

#[test]
fn q_restores_the_rendering_mode_it_saved() {
    let result = converted("BT /F1 12 Tf ET q 3 Tr BT 72 700 Td (hidden) Tj ET Q BT 72 680 Td (shown) Tj ET 3 Tr q 0 Tr BT 72 660 Td (inner) Tj ET Q BT 72 640 Td (hidden again) Tj ET");
    assert_eq!(result.paragraphs, ["shown", "inner"]);
}

#[test]
fn mode_seven_is_invisible_like_mode_three() {
    let result = converted("BT /F1 12 Tf 72 700 Td (kept) Tj 7 Tr 0 -20 Td (clip only) Tj 0 Tr 0 -20 Td (kept too) Tj ET");
    assert_eq!(result.paragraphs, ["kept", "kept too"]);
    assert_eq!(invisible_warnings(&result).len(), 1);
}

#[test]
fn modes_other_than_three_and_seven_keep_their_text() {
    for mode in [0, 1, 2, 4, 5, 6] {
        let result = converted(&format!(
            "BT /F1 12 Tf {mode} Tr 72 700 Td (text in mode {mode}) Tj ET"
        ));
        assert_eq!(
            result.paragraphs,
            [format!("text in mode {mode}")],
            "{mode}"
        );
        assert!(invisible_warnings(&result).is_empty(), "{mode}");
    }
}

#[test]
fn a_form_xobject_starts_in_mode_zero_and_leaves_the_page_mode_alone() {
    let form = form_object("BT /F1 12 Tf 72 700 Td (form text) Tj ET");
    let result = convert_bytes(&pdf(
        b"3 Tr /Fm1 Do BT /F1 12 Tf 72 600 Td (page text) Tj ET",
        &[HELVETICA],
        &[Vec::new(), form],
    ));
    assert_eq!(result.paragraphs, ["form text"]);
    assert_eq!(invisible_warnings(&result).len(), 1);
}

#[test]
fn a_form_xobject_cannot_hide_the_text_that_follows_it() {
    let form = form_object("3 Tr BT /F1 12 Tf 72 700 Td (form hidden) Tj ET");
    let result = convert_bytes(&pdf(
        b"/Fm1 Do BT /F1 12 Tf 72 600 Td (page text) Tj ET",
        &[HELVETICA],
        &[Vec::new(), form],
    ));
    assert_eq!(result.paragraphs, ["page text"]);
}

#[test]
fn a_malformed_rendering_mode_refuses_like_its_neighbours() {
    for operand in ["8", "-1", "1.5", "/Name"] {
        let content = format!("BT /F1 12 Tf {operand} Tr 72 700 Td (x) Tj ET");
        let outcome = docx_xml_of_pdf(&pdf(content.as_bytes(), &[HELVETICA], &[]));
        assert!(outcome.is_err(), "{operand}");
    }
}
