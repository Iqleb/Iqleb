use super::support::*;
use iqleb_core::rich_content::Diagnostic;

#[test]
fn an_ocr_page_keeps_its_scan_and_warns_once() {
    let result = convert_bytes(&pdf(
        b"q 612 0 0 200 0 592 cm /Im1 Do Q BT 3 Tr /F1 12 Tf 20 770 Td (Scanned words here) Tj 0 -14 Td (second line) Tj ET BT 3 Tr /F1 12 Tf 20 700 Td (more) Tj ET",
        &[HELVETICA],
        &[image_object()],
    ));
    assert!(result.paragraphs.is_empty(), "{:?}", result.paragraphs);
    assert_eq!(result.media.len(), 1, "{:?}", result.media);
    let warnings = invisible_warnings(&result);
    assert_eq!(warnings.len(), 1, "{:?}", result.diagnostics);
    assert_eq!(
        warnings[0].message,
        "3 PDF text runs, all on page 1, drawn in an invisible text rendering mode (3 or 7, the layer OCR software adds over a scan) were omitted."
    );
}

#[test]
fn an_ocr_layer_in_an_unreadable_font_does_not_refuse_the_page() {
    let result = convert_bytes(&pdf(
        b"q 612 0 0 200 0 592 cm /Im1 Do Q BT 3 Tr /F1 12 Tf 20 770 Td (\\000A\\000B) Tj ET",
        &[GLYPHLESS],
        &[image_object()],
    ));
    assert!(result.paragraphs.is_empty());
    assert_eq!(invisible_warnings(&result).len(), 1);
}

const KEPT_SUFFIX: &str =
    "kept because the page image could not be embedded, so the page is only its recognised text.";

fn omitted_warnings(converted: &Converted) -> Vec<&Diagnostic> {
    invisible_warnings(converted)
        .into_iter()
        .filter(|diagnostic| diagnostic.message.ends_with("omitted."))
        .collect()
}

fn two_pages(first: (&str, Vec<u8>), second: (&str, Vec<u8>)) -> Vec<u8> {
    scan_pdf(vec![
        (first.0.to_owned(), first.1),
        (second.0.to_owned(), second.1),
    ])
}

const SCAN_PAGE: &str =
    "q 400 0 0 100 50 600 cm /Im0 Do Q BT /F1 12 Tf 3 Tr 60 700 Td (Scanned words here) Tj ET";

#[test]
fn a_flate_scan_with_an_invisible_text_layer_keeps_its_text() {
    let result = convert_bytes(&two_pages(
        (SCAN_PAGE, flate_image_object()),
        (SCAN_PAGE, flate_image_object()),
    ));
    assert_eq!(
        result.paragraphs,
        ["Scanned words here", "Scanned words here"]
    );
    assert!(result.media.is_empty());
    assert!(
        omitted_warnings(&result).is_empty(),
        "{:?}",
        result.diagnostics
    );
    let warnings = kept_warnings(&result);
    assert_eq!(warnings.len(), 1, "{:?}", result.diagnostics);
    assert_eq!(
        warnings[0].message,
        format!("2 PDF text runs on 2 pages, the first on page 1, drawn in an invisible text rendering mode (3 or 7, the layer OCR software adds over a scan) were {KEPT_SUFFIX}")
    );
}

#[test]
fn the_issue_page_converts_to_its_text_with_one_warning() {
    let result = convert_bytes(&pdf(
        b"q 400 0 0 100 50 600 cm /Im1 Do Q BT /F1 12 Tf 3 Tr 60 700 Td (Scanned words here) Tj ET",
        &[HELVETICA],
        &[flate_image_object()],
    ));
    assert_eq!(result.paragraphs, ["Scanned words here"]);
    let warnings = kept_warnings(&result);
    assert_eq!(warnings.len(), 1, "{:?}", result.diagnostics);
    assert_eq!(
        warnings[0].message,
        format!("1 PDF text run, on page 1, drawn in an invisible text rendering mode (3 or 7, the layer OCR software adds over a scan) was {KEPT_SUFFIX}")
    );
    assert!(omitted_warnings(&result).is_empty());
}

#[test]
fn mode_seven_text_is_kept_the_same_way() {
    let result = convert_bytes(&pdf(
        b"q 400 0 0 100 50 600 cm /Im1 Do Q BT /F1 12 Tf 7 Tr 60 700 Td (clip words) Tj 0 -14 Td (second) Tj ET",
        &[HELVETICA],
        &[flate_image_object()],
    ));
    assert_eq!(result.paragraphs, ["clip words", "second"]);
    assert_eq!(kept_warnings(&result).len(), 1);
    assert!(omitted_warnings(&result).is_empty());
}

#[test]
fn a_jpeg_scan_with_an_invisible_text_layer_is_unchanged() {
    let result = convert_bytes(&pdf(
        b"q 400 0 0 100 50 600 cm /Im1 Do Q BT /F1 12 Tf 3 Tr 60 700 Td (Scanned words here) Tj ET",
        &[HELVETICA],
        &[image_object()],
    ));
    assert!(result.paragraphs.is_empty());
    assert_eq!(result.media.len(), 1);
    assert_eq!(omitted_warnings(&result).len(), 1);
    assert!(kept_warnings(&result).is_empty());
}

#[test]
fn visible_text_beside_a_flate_scan_leaves_the_invisible_text_omitted() {
    let result = convert_bytes(&pdf(
        b"q 400 0 0 100 50 600 cm /Im1 Do Q BT /F1 12 Tf 72 500 Td (Visible line) Tj 3 Tr 0 -14 Td (hidden) Tj ET",
        &[HELVETICA],
        &[flate_image_object()],
    ));
    assert_eq!(result.paragraphs, ["Visible line"]);
    assert_eq!(omitted_warnings(&result).len(), 1);
    assert!(kept_warnings(&result).is_empty());
}

#[test]
fn pages_are_judged_one_by_one() {
    let result = convert_bytes(&two_pages(
        (SCAN_PAGE, flate_image_object()),
        (SCAN_PAGE, image_object()),
    ));
    assert_eq!(result.paragraphs, ["Scanned words here"]);
    assert_eq!(result.media.len(), 1);
    let kept = kept_warnings(&result);
    assert_eq!(kept.len(), 1, "{:?}", result.diagnostics);
    assert!(kept[0].message.starts_with("1 PDF text run, on page 1,"));
    let omitted = omitted_warnings(&result);
    assert_eq!(omitted.len(), 1, "{:?}", result.diagnostics);
    assert!(omitted[0].message.starts_with("1 PDF text run, on page 2,"));
}

#[test]
fn an_invisible_only_page_without_any_image_is_unchanged() {
    let result = converted("BT /F1 12 Tf 3 Tr 72 700 Td (hidden) Tj ET");
    assert!(result.paragraphs.is_empty());
    assert_eq!(omitted_warnings(&result).len(), 1);
    assert!(kept_warnings(&result).is_empty());
}
