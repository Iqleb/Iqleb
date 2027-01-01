use super::support::*;
use iqleb_core::rich_content::MailKind;

#[test]
fn encoded_words_decode_in_q_and_b_form() {
    assert_eq!(
        subject_of("Subject: =?UTF-8?Q?Caf=C3=A9_menu?="),
        "Café menu"
    );
    assert_eq!(subject_of("Subject: =?utf-8?B?2YXYsdit2KjYpw==?="), "مرحبا");
}

#[test]
fn whitespace_between_adjacent_encoded_words_is_dropped() {
    assert_eq!(
        subject_of("Subject: =?UTF-8?Q?one?= =?UTF-8?Q?two?= plain =?UTF-8?Q?three?="),
        "onetwo plain three"
    );
}

#[test]
fn encoded_words_use_the_declared_code_page() {
    assert_eq!(
        subject_of("Subject: =?windows-1256?Q?=C7=E1=DA=D1=C8=ED=C9?="),
        "العربية"
    );
    assert_eq!(
        subject_of("Subject: =?windows-1255?Q?=F9=EC=E5=ED?="),
        "שלום"
    );
}

#[test]
fn a_malformed_encoded_word_stays_literal() {
    assert_eq!(
        subject_of("Subject: =?utf-8?X?abc?= =?utf-8?Q?bro ken?="),
        "=?utf-8?X?abc?= =?utf-8?Q?bro ken?="
    );
}

#[test]
fn folded_header_lines_are_unfolded() {
    assert_eq!(
        subject_of("Subject: a long\n subject that\n\twraps"),
        "a long subject that wraps"
    );
}

#[test]
fn header_values_cannot_inject_fields_or_direction_overrides() {
    let document = eml(
        "From: a@example.com\nSubject: =?utf-8?q?hi=0D=0ABcc:_evil@example.com=E2=80=AEgpj?=\n\nbody\n",
    );
    let texts = paragraph_texts(&document);
    assert_eq!(texts[0], "hi Bcc: evil@example.comgpj");
    assert!(!texts
        .iter()
        .any(|paragraph| paragraph.contains("Bcc:") && paragraph.starts_with("Bcc")));
    assert!(!texts[0].contains('\u{202E}'));
}

#[test]
fn the_header_section_lists_from_to_cc_date_and_subject() {
    let document = eml(
        "From: Ann <ann@example.com>\nTo: bob@example.com\nCc: cy@example.com\nDate: Mon, 26 Oct 2026 10:00:00 +0000\nSubject: Plan\n\nbody\n",
    );
    let texts = paragraph_texts(&document);
    assert_eq!(texts[0], "Plan");
    assert_eq!(
        texts[1],
        "From: Ann <ann@example.com>\nTo: bob@example.com\nCc: cy@example.com\nDate: Mon, 26 Oct 2026 10:00:00 +0000"
    );
    assert_eq!(texts[2], "body");
    assert_eq!(document.metadata.title.as_deref(), Some("Plan"));
    assert_eq!(document.metadata.authors, vec!["Ann <ann@example.com>"]);
}

#[test]
fn a_missing_subject_is_named_not_invented() {
    let document = eml("From: a@example.com\n\nbody\n");
    assert_eq!(paragraph_texts(&document)[0], "(no subject)");
    assert_eq!(document.metadata.title, None);
}

#[test]
fn lines_that_are_not_fields_are_skipped_and_counted() {
    let document = eml("From: a@example.com\nnot a field\nSubject: kept\n\nbody\n");
    assert_eq!(paragraph_texts(&document)[0], "kept");
    assert!(reasons(&document).contains(&"mail-header-malformed".to_owned()));
}

#[test]
fn a_message_that_is_only_headers_converts() {
    let document = eml("From: a@example.com\nSubject: nothing else");
    assert_eq!(paragraph_texts(&document)[0], "nothing else");
}

#[test]
fn input_without_any_header_field_is_refused() {
    let (code, message) = refusal("just some text\n\nand more\n", MailKind::Eml);
    assert_eq!(code, "malformed");
    assert!(message.contains("no readable header fields"), "{message}");
}

#[test]
fn a_leading_mbox_envelope_line_and_byte_order_mark_are_tolerated() {
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(
        b"From a@x Mon Oct 26 10:00:00 2026\nFrom: a@x\nSubject: enveloped\n\nbody\n",
    );
    assert_eq!(paragraph_texts(&eml(bytes))[0], "enveloped");
}

#[test]
fn an_oversized_header_block_is_refused() {
    let mut bytes = String::from("From: a@example.com\n");
    for index in 0..20_000 {
        bytes.push_str(&format!("X-Pad-{index}: {}\n", "p".repeat(20)));
    }
    bytes.push_str("\nbody\n");
    let (code, message) = refusal(bytes, MailKind::Eml);
    assert_eq!(code, "limit-exceeded");
    assert!(message.contains("header"), "{message}");
}

#[test]
fn an_oversized_header_field_is_refused() {
    let bytes = format!(
        "From: a@example.com\nSubject: {}\n {}\n\nbody\n",
        "s".repeat(40_000),
        "t".repeat(40_000)
    );
    let (code, message) = refusal(bytes, MailKind::Eml);
    assert_eq!(code, "limit-exceeded");
    assert!(message.contains("header field bytes"), "{message}");
}

#[test]
fn too_many_header_fields_are_refused() {
    let mut bytes = String::from("From: a@example.com\n");
    for index in 0..1_100 {
        bytes.push_str(&format!("X-{index}: v\n"));
    }
    bytes.push_str("\nbody\n");
    let (code, message) = refusal(bytes, MailKind::Eml);
    assert_eq!(code, "limit-exceeded");
    assert!(message.contains("header fields"), "{message}");
}

#[test]
fn an_unsupported_header_charset_keeps_its_ascii() {
    assert_eq!(
        subject_of("Subject: =?x-unknown?Q?abc=C1?= end"),
        "abc\u{FFFD} end"
    );
}

#[test]
fn skipped_header_lines_are_counted_once() {
    let document = eml("garbage\nFrom: a@x\n\nbody\n");
    let note = document
        .diagnostics
        .iter()
        .find(|d| {
            d.reason
                .as_ref()
                .is_some_and(|r| r.id == "mail-header-malformed")
        })
        .expect("note");
    assert_eq!(note.reason.as_ref().unwrap().params["count"], 1u64.into());
}

#[test]
fn a_header_of_unclosed_encoded_words_is_cheap() {
    let subject = "=?a?q?x ".repeat(8_000);
    let document = eml(format!("From: a@x\nSubject: {subject}\n\nbody\n"));
    assert!(paragraph_texts(&document)[0].starts_with("=?a?q?x"));
}

#[test]
fn a_content_type_with_a_comment_keeps_its_type() {
    let document = eml(message(
        "Content-Type: multipart/mixed (a comment); boundary=b\n",
        "--b\n\nin the part\n--b--\n",
    ));
    assert!(all_text(&document).contains("in the part"));
}

#[test]
fn a_continuation_line_without_a_field_is_skipped_and_counted() {
    let document = eml(" orphan continuation\nFrom: a@example.com\nSubject: kept\n\nbody\n");
    assert_eq!(paragraph_texts(&document)[0], "kept");
    assert!(reasons(&document).contains(&"mail-header-malformed".to_owned()));
}
