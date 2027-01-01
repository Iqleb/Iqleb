use super::support::{diagnostic, document, read, refuse, texts};
use iqleb_core::rich_content::HtmlReadError;

fn windows_1256_page(declaration: &str) -> Vec<u8> {
    let mut bytes = format!("<html><head>{declaration}</head><body><p>").into_bytes();
    bytes.extend([0xE3, 0xD1, 0xCD, 0xC8, 0xC7]);
    bytes.extend(b"</p></body></html>");
    bytes
}

#[test]
fn utf8_and_utf16_byte_order_marks_decide_the_encoding() {
    let mut utf8 = vec![0xEF, 0xBB, 0xBF];
    utf8.extend("<p>héllo</p>".as_bytes());
    let report = read(utf8);
    assert_eq!(report.encoding, "utf-8");
    assert_eq!(texts(&report.document), ["héllo"]);

    let mut utf16 = vec![0xFF, 0xFE];
    utf16.extend("<p>héllo</p>".encode_utf16().flat_map(u16::to_le_bytes));
    let report = read(utf16);
    assert_eq!(report.encoding, "utf-16le");
    assert_eq!(texts(&report.document), ["héllo"]);
}

#[test]
fn windows_1256_pages_decode_through_meta_declarations() {
    for declaration in [
        "<meta charset=windows-1256>",
        "<meta http-equiv=\"Content-Type\" content=\"text/html; charset=Windows-1256\">",
        "<META CHARSET='cp1256'>",
    ] {
        let report = read(windows_1256_page(declaration));
        assert_eq!(report.encoding, "windows-1256", "{declaration}");
        assert_eq!(texts(&report.document), ["مرحبا"], "{declaration}");
    }
}

#[test]
fn windows_1255_pages_decode_hebrew() {
    let mut page = b"<meta charset=windows-1255><p>".to_vec();
    page.extend([0xF9, 0xEC, 0xE5, 0xED]);
    let report = read(page);
    assert_eq!(report.encoding, "windows-1255");
    assert_eq!(texts(&report.document), ["שלום"]);
}

#[test]
fn a_content_attribute_without_the_pragma_is_not_a_declaration() {
    let page = windows_1256_page("<meta content=\"text/html; charset=windows-1256\">");
    let report = read(page);
    assert_eq!(report.encoding, "windows-1252");
    assert!(diagnostic(&report.document, "text encoding").is_some());
}

#[test]
fn undeclared_pages_are_utf8_when_valid_and_windows_1252_otherwise() {
    let report = read("<p>café</p>");
    assert_eq!(report.encoding, "utf-8");
    assert!(diagnostic(&report.document, "text encoding").is_none());

    let report = read(b"<p>caf\xE9 \x93quoted\x94</p>");
    assert_eq!(report.encoding, "windows-1252");
    assert_eq!(texts(&report.document), ["café “quoted”"]);
    assert!(diagnostic(&report.document, "text encoding").is_some());
}

#[test]
fn a_declaration_after_the_first_kilobyte_is_ignored() {
    let mut page = vec![b' '; 1100];
    page.extend(b"<meta charset=windows-1256><p>");
    page.extend([0xE3]);
    assert_eq!(read(page).encoding, "windows-1252");
}

#[test]
fn unsupported_declared_encodings_are_refused_by_name() {
    let error = refuse("<meta charset=shift_jis><p>x</p>");
    assert_eq!(
        error,
        HtmlReadError::UnsupportedEncoding {
            label: "shift_jis".into()
        }
    );
    assert_eq!(error.kind(), "unsupported-encoding");
}

#[test]
fn invalid_bytes_in_a_declared_encoding_are_replaced_and_reported() {
    let doc = document(b"<meta charset=utf-8><p>a\xFFb</p>");
    assert_eq!(texts(&doc), ["a\u{FFFD}b"]);
    assert!(diagnostic(&doc, "invalid bytes").is_some());
}
