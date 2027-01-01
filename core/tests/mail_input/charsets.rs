use super::support::*;

#[test]
fn every_iso_8859_6_label_alias_reads_arabic() {
    for label in [
        "iso-8859-6",
        "iso8859-6",
        "iso_8859-6",
        "iso-8859-6-i",
        "iso-8859-6-e",
    ] {
        assert_eq!(
            subject_of(&format!("Subject: =?{label}?Q?=C7?=")),
            "ا",
            "{label}"
        );
    }
}

#[test]
fn every_iso_8859_8_label_alias_reads_hebrew() {
    for label in [
        "iso-8859-8",
        "iso8859-8",
        "iso_8859-8",
        "iso-8859-8-i",
        "iso-8859-8-e",
    ] {
        assert_eq!(
            subject_of(&format!("Subject: =?{label}?Q?=E0?=")),
            "א",
            "{label}"
        );
    }
}

#[test]
fn a_charset_label_is_matched_without_regard_to_case() {
    assert_eq!(subject_of("Subject: =?ISO-8859-6?Q?=C7?="), "ا");
    assert_eq!(subject_of("Subject: =?Iso-8859-8-I?Q?=E0?="), "א");
}

#[test]
fn bytes_without_a_character_in_iso_8859_6_are_replaced_and_counted() {
    let mut bytes = message("Content-Type: text/plain; charset=iso-8859-6\n", "a");
    bytes.extend_from_slice(&[0xA1, b'b', b'\n']);
    let document = eml(bytes);
    assert_eq!(paragraph_texts(&document)[2], "a\u{FFFD}b");
    assert!(document.diagnostics.iter().any(|diagnostic| diagnostic
        .message
        .contains("not valid iso-8859-6 were replaced with U+FFFD: 1.")));
}

#[test]
fn a_comment_after_a_charset_is_ignored() {
    for charset in ["utf-8 (Unicode)", "utf-8(Unicode)", "\" utf-8\""] {
        let document = eml(message(
            &format!("Content-Type: text/plain; charset={charset}\n"),
            "café\n",
        ));
        assert_eq!(paragraph_texts(&document)[2], "café", "{charset}");
    }
}

#[test]
fn a_plain_body_that_wrongly_names_us_ascii_is_read_like_one_without_a_charset() {
    let body = |charset: &str, last: &[u8]| {
        let mut bytes = message(
            &format!("Content-Type: text/plain; charset={charset}\n"),
            "caf",
        );
        bytes.extend_from_slice(last);
        let document = eml(bytes);
        (paragraph_texts(&document).remove(2), reasons(&document))
    };
    for charset in ["us-ascii", "ASCII", "\"US-ASCII\"", "ansi_x3.4-1968"] {
        assert_eq!(body(charset, "é".as_bytes()), ("café".to_owned(), vec![]));
        let (text, reasons) = body(charset, b"\xe9");
        assert_eq!(text, "café");
        assert_eq!(reasons, ["mail-charset-assumed"]);
        assert_eq!(body(charset, b"e"), ("cafe".to_owned(), vec![]));
    }
    assert_eq!(body("iso-8859-1", "é".as_bytes()).0, "cafÃ©");
}

#[test]
fn an_html_body_that_names_us_ascii_is_read_as_browsers_read_it() {
    let mut bytes = message("Content-Type: text/html; charset=us-ascii\n", "<p>caf");
    bytes.extend_from_slice(b"\xe9</p>");
    assert!(all_text(&eml(bytes)).contains("café"));
}
