use super::support::*;
use iqleb_core::rich_content::{DocumentBlock, MailKind};

#[test]
fn an_mboxrd_mailbox_becomes_one_document_with_numbered_messages() {
    let document = mbox(fixture_bytes("mboxrd.mbox"));
    assert_eq!(
        headings(&document),
        vec![
            "Message 1 of 4: Message number 1",
            "Message 2 of 4: Message number 2",
            "Message 3 of 4: Message number 3",
            "Message 4 of 4: Message number 4",
        ]
    );
    let page_breaks = blocks(&document)
        .iter()
        .filter(|block| matches!(block, DocumentBlock::PageBreak))
        .count();
    assert_eq!(page_breaks, 3);
}

#[test]
fn mboxrd_quoting_is_removed_one_level() {
    let document = mbox(fixture_bytes("mboxrd.mbox"));
    let text = all_text(&document);
    assert!(
        text.contains("From the earlier thread\n>From deeper"),
        "{text}"
    );
}

#[test]
fn mboxcl2_content_length_keeps_unquoted_from_lines_inside_a_message() {
    let document = mbox(fixture_bytes("mboxcl2.mbox"));
    assert_eq!(headings(&document).len(), 3);
    let text = all_text(&document);
    assert!(
        text.contains("From someone Mon Oct 26 00:00:00 2026\nstill the same message"),
        "{text}"
    );
}

#[test]
fn a_from_line_only_separates_messages_after_a_blank_line() {
    let document = mbox(
        "From a@x Mon Oct 26 10:00:00 2026\nFrom: a@x\nSubject: one\n\nbody\nFrom not a separator\nmore\n\nFrom b@x Mon Oct 26 10:01:00 2026\nFrom: b@x\nSubject: two\n\nbody two\n",
    );
    assert_eq!(headings(&document).len(), 2);
    assert!(all_text(&document).contains("From not a separator"));
}

#[test]
fn a_lying_content_length_falls_back_to_separator_scanning() {
    let document = mbox(fixture_bytes_named("content-length-lies"));
    assert_eq!(headings(&document).len(), 2);
}

fn fixture_bytes_named(name: &str) -> Vec<u8> {
    std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("fuzz/corpus/mbox_import")
            .join(format!("{name}.mbox")),
    )
    .expect("seed")
}

#[test]
fn crlf_mailboxes_read() {
    let document = mbox(fixture_bytes_named("mboxo-crlf"));
    assert_eq!(headings(&document).len(), 2);
}

#[test]
fn a_file_without_an_envelope_line_is_one_message() {
    let document = mbox(fixture_bytes_named("no-leading-from"));
    assert_eq!(headings(&document), vec!["Message 1 of 1: not an envelope"]);
}

#[test]
fn an_empty_mailbox_is_refused() {
    for bytes in ["", "\n\n\n"] {
        let (code, message) = refusal(bytes, MailKind::Mbox);
        assert_eq!(code, "unsupported-content");
        assert!(message.contains("no messages"), "{message}");
    }
}

#[test]
fn an_unreadable_message_is_marked_in_place_and_counted() {
    let document = mbox(fixture_bytes_named("encrypted-among-plain"));
    let texts = paragraph_texts(&document);
    assert!(texts.iter().any(|t| t == "Message 1 of 3: ok"), "{texts:?}");
    assert!(texts.iter().any(|t| t == "Message 2 of 3"), "{texts:?}");
    assert!(
        texts.iter().any(|t| t == "Message 3 of 3: after"),
        "{texts:?}"
    );
    assert!(
        texts
            .iter()
            .any(|t| t.starts_with("This message could not be read (encrypted)")),
        "{texts:?}"
    );
    assert!(reasons(&document).contains(&"mail-message-unreadable".to_owned()));
}

#[test]
fn a_utf16_mailbox_is_refused_as_a_utf16_message_is() {
    let text = String::from_utf8(fixture_bytes("mboxrd.mbox")).unwrap();
    for encode in [u16::to_le_bytes, u16::to_be_bytes] {
        for mark in ["\u{FEFF}", ""] {
            let bytes: Vec<u8> = format!("{mark}{text}")
                .encode_utf16()
                .flat_map(encode)
                .collect();
            let refused = refusal(&bytes, MailKind::Mbox);
            assert_eq!(refused, refusal(&bytes, MailKind::Eml));
            assert!(
                refused.1.contains("no readable header fields"),
                "{refused:?}"
            );
        }
    }
}

#[test]
fn a_mailbox_with_no_readable_message_is_refused_with_the_first_reason() {
    let unreadable = "From a@example.com Thu Jan  1 00:00:00 2026\nno header field\n\n";
    let encrypted = "From a@example.com Thu Jan  1 00:00:00 2026\nContent-Type: multipart/encrypted; boundary=x\n\n--x--\n\n";
    let (code, _) = refusal([encrypted, unreadable].concat(), MailKind::Mbox);
    assert_eq!(code, "encrypted");
    let (code, _) = refusal([unreadable, encrypted].concat(), MailKind::Mbox);
    assert_eq!(code, "malformed");
}

#[test]
fn a_hostile_message_does_not_stop_the_mailbox() {
    let document = mbox(fixture_bytes_named("deep-in-mbox"));
    let texts = paragraph_texts(&document);
    assert!(
        texts.iter().any(|t| t.contains("MIME nesting depth")),
        "{texts:?}"
    );
    assert!(texts.iter().any(|t| t == "after"), "{texts:?}");
}

#[test]
fn a_large_mailbox_converts_with_every_message_in_order() {
    let mut mailbox = String::new();
    let body = "A line of ordinary message text that repeats.\n".repeat(20);
    for index in 0..5_000 {
        mailbox.push_str(&format!(
            "From s{index}@x Mon Oct 26 10:00:00 2026\nFrom: s{index}@x\nSubject: number {index}\n\n{body}\n"
        ));
    }
    let document = mbox(mailbox);
    let headings = headings(&document);
    assert_eq!(headings.len(), 5_000);
    assert_eq!(headings[0], "Message 1 of 5000: number 0");
    assert_eq!(headings[4_999], "Message 5000 of 5000: number 4999");
}

#[test]
fn an_mbox_metadata_carries_no_single_message_title() {
    let document = mbox(fixture_bytes("mboxrd.mbox"));
    assert_eq!(document.metadata.title, None);
    assert!(document.metadata.authors.is_empty());
}

#[test]
fn a_byte_order_mark_before_the_first_envelope_loses_nothing() {
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(
        b"From a@x Mon Oct 26 10:00:00 2026\nFrom: a@x\nSubject: first\n\nbody1\n\nFrom b@x Mon Oct 26 10:01:00 2026\nFrom: b@x\nSubject: second\n\nbody2\n",
    );
    let document = mbox(bytes);
    let texts = paragraph_texts(&document);
    assert!(texts.iter().any(|t| t == "body1"), "{texts:?}");
    assert!(texts.iter().any(|t| t == "body2"), "{texts:?}");
    assert!(reasons(&document).is_empty(), "{:?}", reasons(&document));
}
