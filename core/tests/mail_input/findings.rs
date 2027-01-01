use super::support::*;
use iqleb_core::rich_content::{Document, DocumentBlock};

fn messages_containing(document: &Document, needle: &str) -> Vec<String> {
    document
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.message.contains(needle))
        .map(|diagnostic| diagnostic.message.clone())
        .collect()
}

fn text_parts(parts: &[(String, usize)]) -> Vec<u8> {
    let mut bytes = message("Content-Type: multipart/mixed; boundary=b\n", "").to_vec();
    for (label, high_bytes) in parts {
        bytes.extend_from_slice(
            format!("--b\nContent-Type: text/plain; charset={label}\n\nx").as_bytes(),
        );
        bytes.extend(std::iter::repeat_n(0xC4u8, *high_bytes));
        bytes.push(b'\n');
    }
    bytes.extend_from_slice(b"--b--\n");
    bytes
}

fn labelled(count: usize) -> Vec<(String, usize)> {
    (1..=count)
        .map(|index| (format!("zz{index:02}"), 1))
        .collect()
}

#[test]
fn a_charset_label_is_cut_to_thirty_two_characters_in_the_note() {
    let label = "x".repeat(40);
    let document = eml(text_parts(&[(label, 1)]));
    let notes = messages_containing(&document, "charset is not read");
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(
        notes[0].starts_with(&format!("The {} charset", "x".repeat(32))),
        "{notes:?}"
    );
}

#[test]
fn at_most_sixteen_unsupported_charsets_are_noted() {
    let document = eml(text_parts(&labelled(17)));
    let notes = messages_containing(&document, "charset is not read");
    assert_eq!(notes.len(), 16, "{notes:?}");
    assert!(!notes.iter().any(|note| note.contains("zz17")), "{notes:?}");
}

#[test]
fn at_most_sixteen_charsets_are_counted_for_replaced_bytes_and_known_ones_keep_counting() {
    let mut parts = labelled(16);
    parts.push(("zz01".to_owned(), 3));
    parts.push(("zz17".to_owned(), 1));
    let document = eml(text_parts(&parts));
    let notes = messages_containing(&document, "were replaced with U+FFFD");
    assert_eq!(notes.len(), 16, "{notes:?}");
    assert!(
        notes
            .iter()
            .any(|note| note.contains("not valid zz01 were replaced with U+FFFD: 4.")),
        "{notes:?}"
    );
    assert!(!notes.iter().any(|note| note.contains("zz17")), "{notes:?}");
}

#[test]
fn replaced_bytes_of_one_charset_add_up_across_the_messages_of_a_mailbox() {
    let message_with = |number: usize| {
        format!(
            "From s@x Mon Oct 26 10:00:00 2026\nFrom: a@x\nSubject: m{number}\nContent-Type: text/plain; charset=zz01\n\nxéé\n\n"
        )
    };
    let document = mbox(format!("{}{}", message_with(1), message_with(2)));
    let notes = messages_containing(&document, "were replaced with U+FFFD");
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].ends_with(": 8."), "{notes:?}");
}

#[test]
fn attachments_are_counted_across_the_messages_of_a_mailbox() {
    let message_with = |number: usize| {
        format!(
            "From s@x Mon Oct 26 10:00:00 2026\nFrom: a@x\nSubject: m{number}\nContent-Type: multipart/mixed; boundary=b\n\n--b\nContent-Type: text/plain\n\nbody\n--b\nContent-Type: application/zip\nContent-Disposition: attachment; filename=a.zip\n\nx\n--b--\n\n"
        )
    };
    let document = mbox(format!("{}{}", message_with(1), message_with(2)));
    let notes = messages_containing(&document, "never extracted");
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].ends_with(": 2."), "{notes:?}");
}

#[test]
fn the_first_message_of_a_mailbox_is_not_preceded_by_a_page_break_when_it_is_unreadable() {
    let document = mbox(
        "From s@x Mon Oct 26 10:00:00 2026\nFrom: a@x\nSubject: sealed\nContent-Type: multipart/encrypted; boundary=e\n\n--e\n\nx\n--e--\n\nFrom s@x Mon Oct 26 10:01:00 2026\nFrom: a@x\nSubject: fine\n\nbody\n",
    );
    let blocks = blocks(&document);
    assert!(
        matches!(&blocks[0], DocumentBlock::Paragraph(_)),
        "{:?}",
        blocks[0]
    );
    assert_eq!(
        blocks
            .iter()
            .filter(|block| matches!(block, DocumentBlock::PageBreak))
            .count(),
        1
    );
    assert_eq!(paragraph_texts(&document)[0], "Message 1 of 2");
}
