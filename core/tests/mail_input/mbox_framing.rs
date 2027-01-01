use super::support::*;

#[test]
fn a_framed_message_ending_at_the_end_of_the_file_keeps_its_inner_from_lines() {
    let body = "line\n\nFrom inner\nend\n";
    let mailbox = format!(
        "From a Mon Oct 26 10:00:00 2026\nFrom: a@x\nSubject: one\n\nfirst\n\nFrom b Mon Oct 26 10:01:00 2026\nFrom: b@x\nSubject: two\nContent-Length: {}\n\n{body}",
        body.len()
    );
    let document = mbox(mailbox);
    assert_eq!(headings(&document).len(), 2);
    assert!(all_text(&document).contains("From inner"));
}

#[test]
fn an_envelope_line_followed_by_a_blank_line_and_an_envelope_line_is_an_empty_message() {
    let document = mbox(
        "From a Mon Oct 26 10:00:00 2026\n\nFrom b Mon Oct 26 10:01:00 2026\nFrom: b@x\nSubject: two\n\nbody\n",
    );
    assert_eq!(headings(&document).len(), 2);
}

#[test]
fn blank_lines_before_the_first_envelope_line_are_skipped() {
    let document = mbox("\n\nFrom a Mon Oct 26 10:00:00 2026\nFrom: a@x\nSubject: one\n\nbody\n");
    assert_eq!(headings(&document).len(), 1);
}

#[test]
fn a_mailbox_of_exactly_the_message_limit_is_read() {
    let mailbox = (0..10_000)
        .map(|index| {
            format!("From s@x Mon Oct 26 10:00:00 2026\nFrom: s@x\nSubject: {index}\n\nb\n\n")
        })
        .collect::<String>();
    assert_eq!(headings(&mbox(mailbox)).len(), 10_000);
}

#[test]
fn a_short_content_length_followed_by_text_is_not_trusted() {
    let mailbox = "From a Mon Oct 26 10:00:00 2026\nFrom: a@x\nSubject: one\nContent-Length: 3\n\nabcdef\nghi\n\nFrom b Mon Oct 26 10:01:00 2026\nFrom: b@x\nSubject: two\n\nsecond\n";
    let document = mbox(mailbox);
    let text = all_text(&document);
    assert_eq!(headings(&document).len(), 2, "{text}");
    assert!(text.contains("abcdef"), "{text}");
    assert!(text.contains("ghi"), "{text}");
}
