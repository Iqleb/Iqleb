use super::support::*;

fn subject_and_reasons(subject: &str) -> (String, Vec<String>) {
    let document = eml(format!("From: a@example.com\nSubject: {subject}\n\nbody\n"));
    (
        paragraph_texts(&document).remove(0),
        reasons(&document)
            .into_iter()
            .filter(|reason| reason.starts_with("mail-"))
            .collect(),
    )
}

#[test]
fn header_words_in_cyrillic_chinese_and_japanese_charsets_are_decoded() {
    for (word, expected) in [
        ("=?koi8-r?B?5M/Hz9fP0g==?=", "Договор"),
        ("=?gb2312?B?us/NrA==?=", "合同"),
        ("=?iso-2022-jp?B?GyRCN0BMcz1xGyhC?=", "契約書"),
        ("=?ISO-2022-JP-2?B?GyRCN0BMcz1xGyhC?=", "契約書"),
        ("=?iso-8859-2?Q?=B3=F3d=BC?=", "łódź"),
    ] {
        assert_eq!(
            subject_and_reasons(word),
            (expected.to_owned(), Vec::new()),
            "{word}"
        );
    }
}

#[test]
fn a_header_word_in_an_unread_charset_is_noted_and_leaves_no_escape_bytes() {
    let (subject, reasons) = subject_and_reasons("=?iso-2022-kr?B?GyQpQ2EOR1EPYg==?=");
    assert_eq!(subject, "a\u{FFFD}\u{FFFD}b");
    assert_eq!(
        reasons,
        ["mail-charset-unsupported", "mail-invalid-bytes-replaced"]
    );
}

#[test]
fn a_text_line_in_an_unread_charset_ends_its_shifted_run() {
    let mut bytes = message("Content-Type: text/plain; charset=iso-2022-kr\n", "");
    bytes.extend_from_slice(b"\x1b$)C\x0eGQ\n\nplain\n");
    assert_eq!(
        paragraph_texts(&eml(bytes))[2..],
        ["\u{FFFD}\u{FFFD}", "plain"]
    );
}

#[test]
fn an_attachment_name_in_an_unread_charset_is_noted() {
    for name in [
        "filename=\"=?x-unknown?Q?a=C1?=\"",
        "filename*=x-unknown''a%C1",
    ] {
        let document = eml(message(
            &format!("Content-Type: application/pdf\nContent-Disposition: attachment; {name}\n"),
            "x\n",
        ));
        assert!(all_text(&document).contains("a\u{FFFD} — application/pdf"));
        assert!(
            reasons(&document).contains(&"mail-charset-unsupported".to_owned()),
            "{name}"
        );
    }
}

#[test]
fn an_invalid_byte_in_a_header_word_is_counted_once() {
    let document = eml("From: =?iso-8859-6?Q?=A1?= <a@example.com>\nSubject: s\n\nbody\n");
    assert!(document.diagnostics.iter().any(|diagnostic| diagnostic
        .message
        .contains("not valid iso-8859-6 were replaced with U+FFFD: 1.")));
}

#[test]
fn the_addresses_of_every_to_and_cc_line_are_kept() {
    let document = eml(concat!(
        "From: a@example.com\nTo: b@example.com\nTo:\nCc: d@example.com\n",
        "To: =?koi8-r?B?5M/Hz9fP0g==?= <c@example.com>\nCc: e@example.com\nSubject: s\n\nbody\n"
    ));
    assert_eq!(
        paragraph_texts(&document)[1],
        "From: a@example.com\nTo: b@example.com, Договор <c@example.com>\nCc: d@example.com, e@example.com"
    );
}

#[test]
fn a_body_in_a_multi_byte_charset_is_decoded() {
    for (charset, bytes, expected) in [
        ("iso-2022-jp", b"\x1b$B7@Ls=q\x1b(B".as_slice(), "契約書"),
        ("shift_jis", b"\x8c_\x96\xf1\x8f\x91", "契約書"),
        ("koi8-r", b"\xe4\xcf\xc7\xcf\xd7\xcf\xd2", "Договор"),
    ] {
        let mut mail = message(
            &format!("Content-Type: text/plain; charset={charset}\n"),
            "",
        );
        mail.extend_from_slice(bytes);
        let document = eml(mail);
        assert_eq!(paragraph_texts(&document)[2], expected, "{charset}");
        assert!(reasons(&document).is_empty(), "{charset}");
    }
}

#[test]
fn a_japanese_subject_split_over_several_words_is_whole() {
    for label in ["iso-2022-jp", "ISO-2022-JP", "csISO2022JP"] {
        assert_eq!(
            subject_and_reasons(&format!(
                "=?{label}?B?GyRCN0BMcxsoQg==?=\n =?{label}?B?GyRCPXEbKEI=?="
            )),
            ("契約書".to_owned(), Vec::new()),
            "{label}"
        );
    }
}

#[test]
fn a_character_outside_plain_iso_2022_jp_leaves_no_codes_behind() {
    let (subject, reasons) = subject_and_reasons("=?iso-2022-jp-1?B?YRskKEQwbBsoQmI=?=");
    assert_eq!(subject, "a\u{FFFD}\u{FFFD}b");
    assert!(reasons.contains(&"mail-charset-unsupported".to_owned()));
}

#[test]
fn a_byte_after_a_broken_escape_is_still_read() {
    let (subject, _) = subject_and_reasons("=?x-unknown?Q?a=1B=C1b?=");
    assert_eq!(subject, "a\u{FFFD}b");
}

#[test]
fn half_width_katakana_next_to_an_unread_character_leaves_no_codes_behind() {
    let (subject, _) = subject_and_reasons("=?iso-2022-jp-1?B?GyhJMTIbKEIbJChEMGwbKEI=?=");
    assert_eq!(subject, "\u{FFFD}".repeat(4));
}
