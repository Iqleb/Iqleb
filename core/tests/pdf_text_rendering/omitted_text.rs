use super::support::*;
use crate::pdf_to_docx_support::{pdf_from_objects, stream};

#[test]
fn invisible_text_never_changes_the_layout_of_the_visible_text() {
    let visible = "BT /F1 12 Tf 72 700 Td (Left column text) Tj ET BT /F1 12 Tf 72 680 Td (Second line) Tj ET";
    let layers = [
        "BT /F1 12 Tf 3 Tr 300 700 Td (Right) Tj 0 Tr ET",
        "BT /F1 12 Tf 3 Tr 72 700 Td (Left column text) Tj 0 Tr ET",
        "BT /F1 12 Tf 3 Tr 140 702 Td (overlay) Tj 0 Tr ET",
        "BT /F1 12 Tf 7 Tr 400 681 Td (far right) Tj 0 Tr ET",
        "BT /F1 6 Tf 3 Tr 72 690 Td (tiny) Tj 0 Tr ET",
    ];
    let plain = converted(visible);
    for layer in layers {
        for content in [format!("{layer} {visible}"), format!("{visible} {layer}")] {
            let with_layer = converted(&content);
            assert_eq!(with_layer.paragraphs, plain.paragraphs, "{content}");
            assert_eq!(with_layer.document_xml, plain.document_xml, "{content}");
        }
    }
}

fn encoded(encoding: &str, escaped: &str) -> Vec<String> {
    let font = format!("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica {encoding} >>");
    let content = format!("BT /F1 12 Tf 72 700 Td ({escaped}) Tj ET");
    convert_bytes(&pdf(content.as_bytes(), &[&font], &[])).paragraphs
}

#[test]
fn standard_encoding_reads_0x27_and_0x60_as_curly_quotes() {
    let expected = ["don\u{2019}t \u{2018}x\u{2018} caf\u{D8}"];
    for encoding in [
        "/Encoding /StandardEncoding",
        "/Encoding << /Type /Encoding /BaseEncoding /StandardEncoding >>",
        "/Encoding << /Type /Encoding >>",
        "",
    ] {
        assert_eq!(
            encoded(encoding, "don't `x` caf\\351"),
            expected,
            "{encoding}"
        );
    }
    assert_eq!(
        encoded("/Encoding /StandardEncoding", "plain ascii 0.5 'q'"),
        ["plain ascii 0.5 \u{2019}q\u{2019}"]
    );
}

#[test]
fn other_latin_encodings_keep_0x27_and_0x60_as_ascii() {
    for (encoding, high) in [
        ("/Encoding /WinAnsiEncoding", "\u{17D}"),
        ("/Encoding /MacRomanEncoding", "\u{E9}"),
        ("/Encoding /PDFDocEncoding", "\u{201D}"),
    ] {
        assert_eq!(
            encoded(encoding, "don't `x` caf\\216"),
            [format!("don't `x` caf{high}")],
            "{encoding}"
        );
        assert_eq!(encoded(encoding, "don't `x`"), ["don't `x`"], "{encoding}");
    }
}

#[test]
fn every_text_showing_operator_omits_and_counts_invisible_text() {
    let result = converted("BT /F1 12 Tf 14 TL 72 700 Td 3 Tr [(a) -100 (b)] TJ (c) ' 1 2 (d) \" (e) Tj 0 Tr T* (shown) Tj ET");
    assert_eq!(result.paragraphs, ["shown"]);
    let warnings = invisible_warnings(&result);
    assert_eq!(warnings.len(), 1, "{:?}", result.diagnostics);
    assert!(
        warnings[0]
            .message
            .starts_with("5 PDF text runs, all on page 1,"),
        "{}",
        warnings[0].message
    );
}

#[test]
fn an_invisible_line_shown_by_the_quote_operator_does_not_glue_the_next_line_on() {
    let result =
        converted("BT /F1 12 Tf 14 TL 72 700 Td (first) Tj 3 Tr (hidden) ' 0 Tr (second) Tj ET");
    assert_eq!(result.paragraphs, ["first", "second"]);
}

#[test]
fn invisible_text_inside_an_off_layer_is_reported_as_the_layer_only() {
    let bytes = layered_pdf(
        b"/OC /MC0 BDC BT /F1 12 Tf 3 Tr 72 700 Td (in the layer) Tj ET EMC BT /F1 12 Tf 0 Tr 72 680 Td (shown) Tj ET",
        &[HELVETICA],
        &[],
        "/OCProperties << /OCGs [20 0 R] /D << /OFF [20 0 R] >> >>",
        "/Properties << /MC0 20 0 R >>",
    );
    let mut with_group = bytes.clone();
    with_group.truncate(with_group.len() - "trailer << /Root 1 0 R >>\n%%EOF\n".len());
    with_group.extend_from_slice(
        b"20 0 obj\n<< /Type /OCG /Name (L) >>\nendobj\ntrailer << /Root 1 0 R >>\n%%EOF\n",
    );
    let result = convert_bytes(&with_group);
    assert_eq!(result.paragraphs, ["shown"]);
    assert!(
        invisible_warnings(&result).is_empty(),
        "{:?}",
        result.diagnostics
    );
    assert!(result
        .diagnostics
        .iter()
        .any(|d| d.construct == "optional content"));
}

fn pages_pdf(contents: &[&str]) -> Vec<u8> {
    let count = contents.len();
    let first_page = 4;
    let kids = (0..count)
        .map(|index| format!("{} 0 R", first_page + 2 * index))
        .collect::<Vec<_>>()
        .join(" ");
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!("<< /Type /Pages /Kids [{kids}] /Count {count} >>"),
        HELVETICA.to_owned(),
    ];
    for (index, content) in contents.iter().enumerate() {
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents {} 0 R /Resources << /Font << /F1 3 0 R >> >> >>",
            first_page + 2 * index + 1
        ));
        objects.push(stream(content));
    }
    pdf_from_objects("1.4", &objects)
}

#[test]
fn empty_invisible_strings_are_neither_counted_nor_warned() {
    let result = converted("BT /F1 12 Tf 72 700 Td 3 Tr () Tj [() -50 ()] TJ 0 Tr (shown) Tj ET");
    assert_eq!(result.paragraphs, ["shown"]);
    assert!(
        invisible_warnings(&result).is_empty(),
        "{:?}",
        result.diagnostics
    );
}

#[test]
fn the_warning_counts_only_pages_that_have_invisible_text() {
    let hidden = "BT /F1 12 Tf 72 700 Td 3 Tr (a) Tj (b) Tj ET";
    let shown = "BT /F1 12 Tf 72 700 Td 0 Tr (shown) Tj ET";
    let result = convert_bytes(&pages_pdf(&[hidden, shown, hidden]));
    let warnings = invisible_warnings(&result);
    assert_eq!(warnings.len(), 1, "{:?}", result.diagnostics);
    assert!(
        warnings[0]
            .message
            .starts_with("4 PDF text runs on 2 pages, the first on page 1,"),
        "{}",
        warnings[0].message
    );
    let later = convert_bytes(&pages_pdf(&[shown, hidden, shown, hidden]));
    let warnings = invisible_warnings(&later);
    assert!(
        warnings[0]
            .message
            .starts_with("4 PDF text runs on 2 pages, the first on page 2,"),
        "{}",
        warnings[0].message
    );
    assert_eq!(warnings[0].location.page, Some(2));
}
