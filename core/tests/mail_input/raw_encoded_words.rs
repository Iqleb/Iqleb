use super::support::*;

const CYRILLIC: &[u8] = b"\xcf\xf0\xe8\xe2\xe5\xf2";

fn word(charset: &str, encoding: &str, payload: &[u8]) -> Vec<u8> {
    [
        format!("=?{charset}?{encoding}?").as_bytes(),
        payload,
        b"?=",
    ]
    .concat()
}

#[test]
fn raw_bytes_in_a_word_are_read_in_the_charset_the_word_names() {
    for (raw, expected) in [
        (word("windows-1251", "Q", CYRILLIC), "Привет"),
        (word("windows-1251*ru", "q", CYRILLIC), "Привет"),
        (word("iso-8859-1", "Q", b"J\xfcrgen_=DC"), "Jürgen Ü"),
        (word("shift_jis", "Q", b"\x93\xfa\x96{"), "日本"),
        (word("windows-1251", "B", b"z/Do4uXy\xfc"), "Привет"),
    ] {
        assert_eq!(subject(&raw, "utf-8"), (expected.to_owned(), Vec::new()));
    }
}

#[test]
fn the_rest_of_the_header_keeps_its_own_charset() {
    for encoded in [
        word("windows-1251", "Q", CYRILLIC),
        word("windows-1251", "B", b"z/Do4uXy"),
    ] {
        let raw = [&encoded, b" J\xfcrgen".as_slice()].concat();
        assert_eq!(
            subject(&raw, "iso-8859-1"),
            ("Привет Jürgen".to_owned(), Vec::new())
        );
        let (text, reasons) = subject(&raw, "utf-8");
        assert_eq!(text, "Привет Jürgen");
        assert_eq!(reasons, ["mail-charset-assumed"]);
        let raw = [&encoded, " é".as_bytes()].concat();
        assert_eq!(subject(&raw, "koi8-r"), ("Привет é".to_owned(), Vec::new()));
    }
}

#[test]
fn a_character_split_over_two_raw_words_is_whole() {
    let raw = [
        word("gb2312", "Q", b"\xc4"),
        b" ".to_vec(),
        word("gb2312", "Q", b"\xe3\xba\xc3"),
    ]
    .concat();
    assert_eq!(subject(&raw, "utf-8"), ("你好".to_owned(), Vec::new()));
}

#[test]
fn a_raw_word_of_the_longest_allowed_length_is_read() {
    let raw = word("gb2312", "Q", &b"\xc4\xe3".repeat(256));
    assert_eq!(subject(&raw, "utf-8"), ("你".repeat(256), Vec::new()));
}

#[test]
fn bytes_that_the_charset_of_the_word_lacks_are_replaced_and_counted() {
    let (text, reasons) = subject(&word("shift_jis", "Q", b"J\xffrgen"), "iso-8859-1");
    assert_eq!(text, "J\u{FFFD}rgen");
    assert_eq!(reasons, ["mail-invalid-bytes-replaced"]);
}

#[test]
fn a_word_that_wrongly_names_utf_8_is_read_as_the_header_is() {
    let raw = word("utf-8", "Q", b"J\xfcrgen");
    for named in [&raw, &word("UTF8", "Q", b"J\xfcrgen")] {
        assert_eq!(
            subject(named, "iso-8859-1"),
            ("Jürgen".to_owned(), Vec::new())
        );
    }
    let (text, reasons) = subject(&raw, "utf-8");
    assert_eq!(text, "Jürgen");
    assert_eq!(reasons, ["mail-charset-assumed"]);
}

#[test]
fn valid_utf_8_in_a_word_is_read_in_the_charset_the_word_names() {
    let encoded = word("iso-8859-1", "Q", "Jü".as_bytes());
    assert_eq!(subject(&encoded, "utf-8").0, "JÃ¼");
    let raw = [&encoded, b" \xfc".as_slice()].concat();
    assert_eq!(subject(&raw, "iso-8859-1").0, "JÃ¼ ü");
}

#[test]
fn raw_words_in_addresses_and_the_author_are_read_and_quoted() {
    let name = word("windows-1251", "Q", &[b"Doe,_", CYRILLIC].concat());
    let document = eml([
        b"From: ",
        name.as_slice(),
        b" <a@x>\nTo: ",
        &name,
        b" <b@x>\nSubject: s\n\nbody\n",
    ]
    .concat());
    assert_eq!(
        paragraph_texts(&document)[1],
        "From: \"Doe, Привет\" <a@x>\nTo: \"Doe, Привет\" <b@x>"
    );
    assert_eq!(document.metadata.authors, ["\"Doe, Привет\" <a@x>"]);
    assert!(reasons(&document).is_empty());
}

#[test]
fn raw_words_in_an_attachment_name_are_read() {
    let name = word("windows-1251", "Q", CYRILLIC);
    for parameter in [
        "Content-Disposition: attachment; filename",
        "X-A: b\nContent-Type: a/b; name",
    ] {
        let document = eml([
            b"Subject: s\nContent-Type: multipart/mixed; boundary=m\n\n--m\n",
            parameter.as_bytes(),
            b"=\"",
            &name,
            b".pdf\"\n\nx\n--m\nContent-Type: text/plain; charset=iso-8859-1\n\nbody\n--m--\n",
        ]
        .concat());
        assert!(all_text(&document).contains("Привет.pdf — "), "{parameter}");
        assert_eq!(reasons(&document), ["mail-attachments-listed"]);
    }
}
