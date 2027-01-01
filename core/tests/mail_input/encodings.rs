use super::support::*;

#[test]
fn quoted_printable_decodes_soft_breaks_and_escapes() {
    let document = eml(message(
        "Content-Type: text/plain; charset=utf-8\nContent-Transfer-Encoding: quoted-printable\n",
        "caf=C3=A9 and a very long line that =\ncontinues here\nends with a space =20\n",
    ));
    let texts = paragraph_texts(&document);
    assert_eq!(
        texts[2],
        "café and a very long line that continues here\nends with a space"
    );
}

#[test]
fn base64_bodies_decode_with_line_wrapping_and_noise() {
    let document = eml(message(
        "Content-Type: text/plain; charset=utf-8\nContent-Transfer-Encoding: base64\n",
        "SGVsbG8s\nIHdvcmxk\nIQ==\n",
    ));
    assert_eq!(paragraph_texts(&document)[2], "Hello, world!");
}

#[test]
fn windows_1256_and_1255_fixtures_decode_in_logical_order() {
    let arabic = eml(fixture_bytes("arabic-windows-1256.eml"));
    let texts = paragraph_texts(&arabic);
    assert_eq!(texts[0], "اجتماع الأسبوع");
    assert!(
        texts[1].contains("From: سارة <sara@example.com>"),
        "{}",
        texts[1]
    );
    assert_eq!(
        texts[2],
        "مرحبا،\nنلتقي يوم الأحد في الساعة العاشرة.\nشكرا لكم"
    );
    let hebrew = eml(fixture_bytes("hebrew-windows-1255.eml"));
    let texts = paragraph_texts(&hebrew);
    assert_eq!(texts[0], "פגישת צוות");
    assert_eq!(
        texts[2],
        "שלום לכולם,\nהפגישה תתקיים ביום ראשון בעשר.\nתודה"
    );
}

#[test]
fn right_to_left_paragraphs_carry_their_direction() {
    use iqleb_core::rich_content::{DocumentBlock, TextDirection};
    let document = eml(fixture_bytes("arabic-utf8.eml"));
    let body = blocks(&document)
        .iter()
        .filter_map(|block| match block {
            DocumentBlock::Paragraph(paragraph) => Some(paragraph),
            _ => None,
        })
        .find(|paragraph| text(paragraph).starts_with("مرحبا"))
        .expect("Arabic body");
    assert_eq!(body.style.direction, TextDirection::RightToLeft);
}

#[test]
fn iso_8859_6_and_8859_8_are_read() {
    let arabic = eml(message(
        "Content-Type: text/plain; charset=iso-8859-6\nContent-Transfer-Encoding: quoted-printable\n",
        "=E5=D1=CD=C8=C7\n",
    ));
    assert_eq!(paragraph_texts(&arabic)[2], "مرحبا");
    let hebrew = eml(message(
        "Content-Type: text/plain; charset=iso-8859-8\nContent-Transfer-Encoding: quoted-printable\n",
        "=F9=EC=E5=ED\n",
    ));
    assert_eq!(paragraph_texts(&hebrew)[2], "שלום");
}

#[test]
fn undeclared_eight_bit_text_is_read_as_windows_1252_with_a_note() {
    let mut bytes = message("", "caf").clone();
    bytes.extend_from_slice(&[0xE9, b'\n']);
    let document = eml(bytes);
    assert_eq!(paragraph_texts(&document)[2], "café");
    assert!(reasons(&document).contains(&"mail-charset-assumed".to_owned()));
}

#[test]
fn undeclared_utf8_needs_no_note() {
    let document = eml(message("", "café\n"));
    assert_eq!(paragraph_texts(&document)[2], "café");
    assert!(reasons(&document).is_empty());
}

#[test]
fn invalid_bytes_in_a_declared_charset_are_replaced_and_counted() {
    let mut bytes = message("Content-Type: text/plain; charset=utf-8\n", "a");
    bytes.extend_from_slice(&[0xFF, 0xFF, b'b', b'\n']);
    let document = eml(bytes);
    assert_eq!(paragraph_texts(&document)[2], "a\u{FFFD}\u{FFFD}b");
    assert!(reasons(&document).contains(&"mail-invalid-bytes-replaced".to_owned()));
}

#[test]
fn an_unsupported_charset_keeps_ascii_and_says_so() {
    let mut bytes = message("Content-Type: text/plain; charset=x-unknown\n", "ok ");
    bytes.extend_from_slice(&[0xC4, 0xE3, b'\n']);
    let document = eml(bytes);
    assert_eq!(paragraph_texts(&document)[2], "ok \u{FFFD}\u{FFFD}");
    assert!(reasons(&document).contains(&"mail-charset-unsupported".to_owned()));
}

#[test]
fn an_html_part_in_windows_1252_keeps_its_characters_whatever_its_meta_says() {
    let document = eml(fixture_bytes("outlook-html-only.eml"));
    let text = all_text(&document);
    assert!(
        text.contains("your invoice is ready – total €120."),
        "{text}"
    );
}

#[test]
fn quoted_printable_crlf_lines_carry_no_trailing_whitespace() {
    let document = eml(message(
        "Content-Type: text/plain; charset=utf-8\nContent-Transfer-Encoding: quoted-printable\n",
        "first line   \r\nsecond line\r\n",
    ));
    let rendered = blocks(&document)
        .iter()
        .filter_map(|block| match block {
            iqleb_core::rich_content::DocumentBlock::Paragraph(paragraph) => Some(text(paragraph)),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("|");
    assert!(rendered.contains("first line\nsecond line"), "{rendered}");
}
