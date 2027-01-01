use super::support::*;
use iqleb_core::rich_content::{read_fb2, TextDirection};

#[test]
fn windows_1251_cyrillic_is_decoded() {
    let report = read_fb2(&fixture("pushkin-windows-1251.fb2")).expect("read fixture");
    assert_eq!(report.encoding, "windows-1251");
    let document = report.document;
    assert_eq!(document.metadata.authors, ["Александр Сергеевич Пушкин"]);
    assert_eq!(document.metadata.language.as_deref(), Some("ru"));
    assert_eq!(
        paragraph_texts(&document),
        [
            "К ***",
            "Я помню чудное мгновенье:",
            "Передо мной явилась ты,",
            "Как мимолетное виденье,",
            "Как гений чистой красоты.",
            "1825",
        ]
    );
}

#[test]
fn arabic_paragraphs_are_right_to_left() {
    let document = read_fb2(&fixture("mutanabbi-arabic.fb2"))
        .expect("read fixture")
        .document;
    assert_eq!(document.metadata.title.as_deref(), Some("ديوان المتنبي"));
    assert_eq!(document.metadata.authors, ["أبو الطيب المتنبي"]);
    let paragraphs = paragraphs(&document);
    assert_eq!(text(paragraphs[1]), "الخيل والليل والبيداء تعرفني");
    assert!(paragraphs
        .iter()
        .all(|paragraph| paragraph.style.direction == TextDirection::RightToLeft));
}

#[test]
fn utf16_with_a_byte_order_mark_is_decoded() {
    let source = body("<section><p>Привет, мир</p></section>")
        .replace("encoding=\"UTF-8\"", "encoding=\"UTF-16\"");
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend(source.encode_utf16().flat_map(u16::to_le_bytes));
    let document = read_bytes(bytes).expect("read utf-16");
    assert_eq!(paragraph_texts(&document), ["Привет, мир"]);
}

#[test]
fn a_utf8_byte_order_mark_is_accepted() {
    let mut bytes = b"\xEF\xBB\xBF".to_vec();
    bytes.extend(body("<section><p>bom</p></section>").into_bytes());
    assert_eq!(paragraph_texts(&read_bytes(bytes).expect("read")), ["bom"]);
}

#[test]
fn latin1_is_decoded() {
    let source = body("<section><p>caf\u{e9}</p></section>")
        .replace("encoding=\"UTF-8\"", "encoding=\"ISO-8859-1\"");
    let bytes: Vec<u8> = source.chars().map(|c| c as u8).collect();
    assert_eq!(paragraph_texts(&read_bytes(bytes).expect("read")), ["café"]);
}

#[test]
fn an_unknown_encoding_is_refused_by_name() {
    let source =
        body("<section><p>x</p></section>").replace("encoding=\"UTF-8\"", "encoding=\"koi8-r\"");
    let (code, message) = refusal(source);
    assert_eq!(code, "unsupported-feature");
    assert!(message.contains("koi8-r"), "{message}");
}

#[test]
fn invalid_utf8_is_refused() {
    let mut bytes = body("<section><p>x</p></section>").into_bytes();
    let at = bytes.len() - 40;
    bytes[at] = 0xFF;
    let (code, message) = refusal(bytes);
    assert_eq!(code, "malformed");
    assert!(message.starts_with("fb2-encoding:"), "{message}");
}

#[test]
fn the_refusal_of_invalid_utf8_claims_no_declaration() {
    let declared = body("<section><p>\u{1}</p></section>");
    for source in [
        declared.replace(" encoding=\"UTF-8\"", ""),
        declared.clone(),
    ] {
        let mut bytes = source.into_bytes();
        let at = bytes.iter().position(|&byte| byte == 1).unwrap();
        bytes[at] = 0xFF;
        let (code, message) = refusal(bytes);
        assert_eq!(code, "malformed");
        assert_eq!(
            message,
            format!("fb2-encoding: FictionBook: the book is read as UTF-8, but byte {at} is not valid UTF-8")
        );
    }
}
