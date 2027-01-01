use super::support::*;

const CYRILLIC: &[u8] = b"\xc4\xee\xe3\xee\xe2\xee\xf0";
const CYRILLIC_GUESS: &str = "Äîãîâîð";
const BODY: &str = "Content-Type: text/plain; charset=windows-1251\n\nbody\n";

fn bytes(pieces: &[&[u8]]) -> Vec<u8> {
    pieces.concat()
}

fn with_attachment(name: &[u8], text: &str, text_first: bool) -> Vec<u8> {
    let text = format!("--m\n{text}");
    let attachment = bytes(&[
        b"--m\nContent-Type: application/pdf\nContent-Disposition: attachment; ",
        name,
        b"\n\nx\n",
    ]);
    let head = b"Subject: s\nContent-Type: multipart/mixed; boundary=m\n\n";
    if text_first {
        bytes(&[head, text.as_bytes(), &attachment, b"--m--\n"])
    } else {
        bytes(&[head, &attachment, text.as_bytes(), b"--m--\n"])
    }
}

#[test]
fn a_raw_subject_is_read_in_the_charset_of_the_text() {
    for (raw, charset, expected) in [
        (b"\xe3\xd1\xcd\xc8\xc7".as_slice(), "windows-1256", "مرحبا"),
        (b"\xc4\xe3\xba\xc3", "GB18030", "你好"),
        (b"\x93\xfa\x96{\x8c\xea", "cp932", "日本語"),
        (CYRILLIC, "\"windows-1251\"", "Договор"),
        ("é".as_bytes(), "windows-1251", "é"),
    ] {
        assert_eq!(
            subject(raw, charset),
            (expected.to_owned(), Vec::new()),
            "{charset}"
        );
    }
}

#[test]
fn a_raw_subject_that_no_declared_charset_fits_is_a_noted_guess() {
    for charset in [
        "utf-8",
        "us-ascii",
        "utf-16",
        "iso-2022-jp",
        "x-unknown",
        "iso-2022-kr",
    ] {
        let (text, reasons) = subject(b"caf\xe9!!", charset);
        assert_eq!(text, "café!!", "{charset}");
        assert_eq!(reasons[0], "mail-charset-assumed", "{charset}");
    }
    assert_eq!(subject(b"\x8ea", "iso-8859-2").0, "Ža");
}

#[test]
fn a_raw_subject_without_a_declared_charset_is_a_noted_guess() {
    let document = eml(b"Subject: caf\xe9 \x81\n\nbody\n");
    assert_eq!(paragraph_texts(&document)[0], "café \u{FFFD}");
    assert_eq!(
        reasons(&document),
        ["mail-charset-assumed", "mail-invalid-bytes-replaced"]
    );
    assert!(document.diagnostics[0].message.contains("A header or"));
}

#[test]
fn raw_addresses_and_the_author_follow_the_charset_of_the_text() {
    let document = eml(bytes(&[
        b"From: ",
        CYRILLIC,
        b" <a@example.com>\nTo: ",
        CYRILLIC,
        b" <b@example.com>\nSubject: s\n",
        BODY.as_bytes(),
    ]));
    assert_eq!(
        paragraph_texts(&document)[1],
        "From: Договор <a@example.com>\nTo: Договор <b@example.com>"
    );
    assert_eq!(document.metadata.authors, ["Договор <a@example.com>"]);
    assert!(reasons(&document).is_empty());
}

#[test]
fn a_raw_attachment_name_follows_the_text_before_or_after_it() {
    let name = bytes(&[b"filename=\"", CYRILLIC, b".pdf\""]);
    for text_first in [true, false] {
        let document = eml(with_attachment(&name, BODY, text_first));
        assert!(all_text(&document).contains("Договор.pdf — application/pdf"));
        assert_eq!(reasons(&document), ["mail-attachments-listed"]);
    }
}

#[test]
fn a_text_without_a_charset_leaves_the_choice_to_the_next_text() {
    let document = eml(bytes(&[
        b"Subject: ",
        CYRILLIC,
        b"\nContent-Type: multipart/mixed; boundary=m\n\n--m\n\none\n--m\n",
        b"Content-Type: text/plain; charset=windows-1251\n\ntwo\n--m\n",
        b"Content-Type: text/plain; charset=windows-1256\n\nthree\n--m--\n",
    ]));
    assert_eq!(
        paragraph_texts(&document),
        ["Договор", "one", "two", "three"]
    );
    assert!(reasons(&document).is_empty());
}

#[test]
fn a_raw_attachment_name_read_by_a_guess_is_noted() {
    for name in [
        bytes(&[b"filename=\"", CYRILLIC, b".pdf\""]),
        bytes(&[b"filename*0=\"", CYRILLIC, b"\"; filename*1=.pdf"]),
    ] {
        let document = eml(with_attachment(&name, "\nbody\n", true));
        assert!(all_text(&document).contains(&format!("{CYRILLIC_GUESS}.pdf")));
        assert_eq!(
            reasons(&document),
            ["mail-attachments-listed", "mail-charset-assumed"]
        );
    }
}

#[test]
fn raw_bytes_in_a_parameter_that_is_not_shown_give_no_note() {
    let name = bytes(&[b"x-old=\"", CYRILLIC, b"\"; filename=a.pdf"]);
    let document = eml(with_attachment(&name, "\nbody\n", true));
    assert!(all_text(&document).contains("a.pdf — "));
    assert_eq!(reasons(&document), ["mail-attachments-listed"]);
}

#[test]
fn a_multi_byte_name_that_holds_a_backslash_byte_is_whole() {
    let text = "Content-Type: text/plain; charset=shift_jis\n\nbody\n";
    let document = eml(with_attachment(b"filename=\"\x95\\.pdf\"", text, false));
    assert!(all_text(&document).contains("表.pdf — application/pdf"));
}

#[test]
fn each_message_of_a_mailbox_uses_its_own_charset() {
    let envelope = b"From a@example.com Mon Jan  5 10:00:00 2026\n";
    let document = mbox(bytes(&[
        envelope,
        b"Subject: ",
        CYRILLIC,
        b"\n",
        BODY.as_bytes(),
        b"\n",
        envelope,
        b"Subject: ",
        CYRILLIC,
        b"\n\nbody\n",
    ]));
    let texts = all_text(&document);
    assert!(texts.contains("Message 1 of 2: Договор"));
    assert!(texts.contains(&format!("Message 2 of 2: {CYRILLIC_GUESS}")));
    assert_eq!(reasons(&document), ["mail-charset-assumed"]);
}

#[test]
fn the_cp_names_of_known_charsets_are_read() {
    for (charset, raw, expected) in [
        ("cp932", b"\x93\xfa\x96{\x8c\xea".as_slice(), "日本語"),
        ("CP936", b"\xc4\xe3\xba\xc3", "你好"),
        ("cp949", b"\xbe\xc8\xb3\xe7", "안녕"),
        ("uhc", b"\x8cc\xb9\xe6", "똠방"),
        ("cp950", b"\xc5w\xaa\xef", "歡迎"),
        ("cp874", b"\xb4\xd5", "ดี"),
    ] {
        let head = format!("Subject: s\nContent-Type: text/plain; charset={charset}\n\n");
        let document = eml(bytes(&[head.as_bytes(), raw, b"\n"]));
        assert_eq!(paragraph_texts(&document)[1], expected, "{charset}");
        assert!(reasons(&document).is_empty(), "{charset}");
    }
}
